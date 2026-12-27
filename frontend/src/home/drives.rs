//! The drives on Home: their space, a hint when a disk is failing, and Eject.

use backend_engine::{
    eject::{Care, Health},
    home::{Drive, DriveKind, DriveState},
};
use gpui::Context;

use super::{DriveRow, HomeView, words};
use crate::app::Backend;

impl HomeView {
    pub(super) fn follow_drives(&mut self, cx: &mut Context<Self>) {
        if !self.parts.drives {
            (self.drives, self.drives_task) = (Vec::new(), None);
            return;
        }
        if self.drives_task.is_some() {
            return;
        }
        // Without a thread the page has no drives. The sidebar has the same problem and the engine logs it.
        let Ok(running) = Backend::engine(cx).drives.watch() else { return };
        self.drives_task = Some(cx.spawn(async move |this, cx| {
            while let Some(drives) = running.next().await {
                if this.update(cx, |this, cx| this.show_drives(drives, cx)).is_err() {
                    return;
                }
            }
        }));
    }

    pub(super) fn show_drives(&mut self, drives: Vec<Drive>, cx: &mut Context<Self>) {
        self.drives.retain(|row| drives.iter().any(|drive| drive.root == row.drive.root));
        for drive in drives {
            self.show_drive(drive, cx);
        }
        self.ask_care(cx);
    }

    pub(super) fn show_drive(&mut self, drive: Drive, cx: &mut Context<Self>) {
        let place = self.drives.binary_search_by(|row| row.drive.root.cmp(&drive.root));
        // While it is asked again, the last answer is better than "Checking…".
        if let Ok(place) = place
            && drive.state == DriveState::Waiting
            && self.drives[place].drive.state != DriveState::Waiting
        {
            return;
        }
        let (name, space) = words::drive(&drive);
        let used = match &drive.state {
            DriveState::Ready(volume) if volume.space.total > 0 => {
                Some(1.0 - (volume.space.free as f64 / volume.space.total as f64).min(1.0) as f32)
            }
            _ => None,
        };
        let is_usb = drive.kind == DriveKind::Removable;
        let row = DriveRow { drive, name, space, is_usb, used };
        match place {
            Ok(place) => self.drives[place] = row,
            Err(place) => self.drives.insert(place, row),
        }
        cx.notify();
    }

    /// Asks once for each set of drives that have answered. A network drive has nothing to say here.
    fn ask_care(&mut self, cx: &mut Context<Self>) {
        let own = self.drives.iter().filter(|row| matches!(row.drive.state, DriveState::Ready(_)));
        let own = own.filter(|row| row.drive.kind != DriveKind::Network);
        let roots: Vec<_> = own.map(|row| row.drive.root.clone()).collect();
        if roots.iter().eq(self.care.iter().map(|care| &care.root)) {
            return;
        }
        // Without a thread the drives have no Eject here. The menu of the sidebar still does.
        let Ok(running) = Backend::engine(cx).drives.care(roots) else { return };
        self.care_task = cx.spawn(async move |this, cx| {
            while let Some(care) = running.next().await {
                if this.update(cx, |this, cx| this.show_care(care, cx)).is_err() {
                    return;
                }
            }
        });
    }

    pub(super) fn show_care(&mut self, care: Vec<Care>, cx: &mut Context<Self>) {
        self.care = care;
        cx.notify();
    }

    /// The text of the hint, and whether the drive can be ejected.
    pub(super) fn care_of(&self, row: &DriveRow) -> (Option<&'static str>, bool) {
        let care = self.care.iter().find(|care| care.root == row.drive.root);
        let hint = care.and_then(|care| match care.health? {
            Health::Good => None,
            Health::Warning => Some("home.drive.warning"),
            Health::Bad => Some("home.drive.bad"),
        });
        (hint, care.is_some_and(|care| care.can_eject))
    }
}
