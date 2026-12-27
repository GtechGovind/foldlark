//! What Windows calls while it works: one listener per item, and one for the whole job.

use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
    },
};

use windows::{
    Win32::{
        Foundation::{E_ABORT, HWND},
        UI::Shell::{
            COPYENGINE_S_USER_IGNORED, IFileOperationProgressSink, IFileOperationProgressSink_Impl,
            IFileOperationProgressSink_Vtbl, IOperationsProgressDialog, IOperationsProgressDialog_Impl,
            IOperationsProgressDialog_Vtbl, IShellItem,
            PropertiesSystem::{PDOPS_CANCELLED, PDOPS_RUNNING, PDOPSTATUS},
            SPACTION, TSF_DELETE_RECYCLE_IF_POSSIBLE,
        },
    },
    core::{HRESULT, PCWSTR, Ref, Result},
};

use super::{OperationError, com::Object, items::path_of, perform::Message};

/// Hears about one item, and about everything inside it when it is a folder.
pub(super) struct ItemListener {
    pub index: usize,
    /// The user expects the Recycle Bin, so anything it cannot take must not be deleted.
    pub must_recycle: bool,
    /// Set when the new file has a temporary name and must take the place of an old one.
    pub replaces: Option<Replacement>,
    pub messages: Sender<Message>,
}

/// The last step of replacing a file: the finished new one takes the old one's name.
pub(super) struct Replacement {
    pub to: PathBuf,
    /// Where a moved file goes back to when the old file cannot be replaced.
    pub give_back: Option<PathBuf>,
}

impl Replacement {
    /// Says where the new file is afterwards, and why the old one is still there.
    fn finish(&self, new: &Path) -> (Option<PathBuf>, Option<OperationError>) {
        let Err(reason) = self.swap(new) else { return (Some(self.to.clone()), None) };
        // Windows says "access denied" for a file in use. Opening it, without a change, tells more.
        let reason = File::options().write(true).open(&self.to).err().unwrap_or(reason);
        let undone = match &self.give_back {
            Some(from) => fs::rename(new, from),
            None => fs::remove_file(new),
        };
        // From another drive it cannot go back this way. Then it keeps its temporary name.
        (undone.is_err().then(|| new.to_path_buf()), Some(reason.into()))
    }

    /// Gives the new file the old one's name in one step, also when the old one is read-only.
    fn swap(&self, new: &Path) -> io::Result<()> {
        let rights = fs::metadata(&self.to)?.permissions();
        if !rights.readonly() {
            return fs::rename(new, &self.to);
        }
        let mut writable = rights.clone();
        #[allow(clippy::permissions_set_readonly_false, reason = "on Windows this only clears one attribute")]
        writable.set_readonly(false);
        fs::set_permissions(&self.to, writable)?;
        fs::rename(new, &self.to).inspect_err(|_| {
            // The rename already failed, and its reason is the one to show.
            let _ = fs::set_permissions(&self.to, rights);
        })
    }
}

impl ItemListener {
    /// Tells that this item is done already, without the engine.
    pub fn moved(&self, to: &Path) {
        // Nobody listens any more after a cancel.
        let _ = self.messages.send(Message::Moved { index: self.index, now_at: to.to_owned() });
    }

    /// The object to give to Windows with the item.
    pub fn into_sink(self) -> IFileOperationProgressSink {
        static TABLE: IFileOperationProgressSink_Vtbl =
            IFileOperationProgressSink_Vtbl::new::<Object<IFileOperationProgressSink, ItemListener>, 0>();
        // SAFETY: the table above is made for this exact type.
        unsafe { Object::create(&TABLE, self) }
    }

    fn ended(&self, result: HRESULT, now: Option<&IShellItem>) {
        let mut now_at = now.and_then(path_of);
        // "Ignored" counts as success for Windows, but the item was skipped.
        let skipped = result.is_err() || result == COPYENGINE_S_USER_IGNORED;
        let mut failed = skipped.then(|| OperationError::from_windows(result));
        if let (Some(replacement), None) = (&self.replaces, failed) {
            // Without the new file's place it cannot take over, so the old one stays.
            (now_at, failed) = now_at.map_or((None, Some(OperationError::Failed)), |new| replacement.finish(&new));
        }
        self.send(now_at, failed);
    }

    fn send(&self, now_at: Option<PathBuf>, failed: Option<OperationError>) {
        // The receiver only goes away when the job has ended.
        let _ = self.messages.send(Message::Item { index: self.index, now_at, failed });
    }
}

impl IFileOperationProgressSink_Impl for Object<IFileOperationProgressSink, ItemListener> {
    fn PostRenameItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        result: HRESULT,
        now: Ref<IShellItem>,
    ) -> Result<()> {
        self.value.ended(result, now.as_ref());
        Ok(())
    }

    fn PostMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        result: HRESULT,
        now: Ref<IShellItem>,
    ) -> Result<()> {
        self.value.ended(result, now.as_ref());
        Ok(())
    }

    fn PostCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        result: HRESULT,
        now: Ref<IShellItem>,
    ) -> Result<()> {
        self.value.ended(result, now.as_ref());
        Ok(())
    }

    fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> Result<()> {
        if self.value.must_recycle && !goes_to_bin(flags) {
            self.value.send(None, Some(OperationError::NoRecycleBin));
            // The only answer that keeps the file. It ends the whole job.
            return Err(E_ABORT.into());
        }
        Ok(())
    }

    fn PostDeleteItem(&self, _: u32, _: Ref<IShellItem>, result: HRESULT, now: Ref<IShellItem>) -> Result<()> {
        self.value.ended(result, now.as_ref());
        Ok(())
    }

    fn PostNewItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        result: HRESULT,
        now: Ref<IShellItem>,
    ) -> Result<()> {
        self.value.ended(result, now.as_ref());
        Ok(())
    }

    // Nothing to do for the rest, but Windows expects an answer.
    fn StartOperations(&self) -> Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
}

/// Windows clears this flag when an item is too big, or its place has no bin.
fn goes_to_bin(flags: u32) -> bool {
    flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0.cast_unsigned() != 0
}

/// Stands in for Windows' own progress window: passes numbers on, and tells Windows to stop.
pub(super) struct JobListener {
    pub stop: Arc<AtomicBool>,
    pub messages: Sender<Message>,
}

impl JobListener {
    /// The object to give to Windows as its progress window.
    pub fn into_dialog(self) -> IOperationsProgressDialog {
        static TABLE: IOperationsProgressDialog_Vtbl =
            IOperationsProgressDialog_Vtbl::new::<Object<IOperationsProgressDialog, JobListener>, 0>();
        // SAFETY: the table above is made for this exact type.
        unsafe { Object::create(&TABLE, self) }
    }
}

impl IOperationsProgressDialog_Impl for Object<IOperationsProgressDialog, JobListener> {
    fn UpdateProgress(
        &self,
        _: u64,
        _: u64,
        bytes_done: u64,
        bytes_total: u64,
        items_done: u64,
        items_total: u64,
    ) -> Result<()> {
        // The receiver only goes away when the job has ended.
        let _ = self.value.messages.send(Message::Amount { bytes_done, bytes_total, items_done, items_total });
        Ok(())
    }

    fn GetOperationStatus(&self) -> Result<PDOPSTATUS> {
        Ok(if self.value.stop.load(Ordering::Relaxed) { PDOPS_CANCELLED } else { PDOPS_RUNNING })
    }

    // Nothing to do for the rest, but Windows expects an answer.
    fn StartProgressDialog(&self, _: HWND, _: u32) -> Result<()> {
        Ok(())
    }
    fn StopProgressDialog(&self) -> Result<()> {
        Ok(())
    }
    fn SetOperation(&self, _: SPACTION) -> Result<()> {
        Ok(())
    }
    fn SetMode(&self, _: u32) -> Result<()> {
        Ok(())
    }
    fn UpdateLocations(&self, _: Ref<IShellItem>, _: Ref<IShellItem>, _: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
    fn GetMilliseconds(&self, elapsed: *mut u64, remaining: *mut u64) -> Result<()> {
        for time in [elapsed, remaining] {
            if !time.is_null() {
                // SAFETY: checked above, and Windows gives a place for one number.
                unsafe { time.write(0) };
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_recycle_flag_counts_as_going_to_the_bin() {
        assert!(goes_to_bin(0x80));
        assert!(goes_to_bin(0x8A));
        assert!(!goes_to_bin(0));
        assert!(!goes_to_bin(!0x80));
    }
}
