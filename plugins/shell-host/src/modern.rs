//! Commands of apps that are installed as packages, such as those from the Store. Each package says in its manifest
//! which commands it has for which kinds of files.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use backend_system::shell::registry::Key;
use windows::{
    Win32::{
        Data::Xml::XmlLite::{
            CreateXmlReader, DtdProcessing_Prohibit, IXmlReader, XmlNodeType, XmlNodeType_Element,
            XmlReaderProperty_DtdProcessing,
        },
        UI::Shell::SHCreateMemStream,
    },
    core::{GUID, Interface, PCWSTR, Result},
};

use crate::add_ons::parse;

/// Packages with parts that other programs may load.
const WITH_PARTS: &str = r"PackagedCom\Package";
const PACKAGES: &str = r"Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";
/// Real ones have a few hundred kilobytes at most.
const LARGEST: u64 = 4 << 20;

/// The kind of a command that a cloud service has for its own files, whatever they are.
pub const CLOUD: &str = "CloudFiles";

/// One command for one kind of file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Modern {
    /// As in the registry, such as `*`, `.png` or `Directory`. Or [`CLOUD`].
    pub kind: String,
    pub class: GUID,
    /// The name of the package without its version.
    pub package: String,
    /// Where the package is.
    pub folder: PathBuf,
}

/// All of them. Read once, because this program ends itself a minute after its last use.
pub fn all() -> &'static [Modern] {
    static ALL: OnceLock<Vec<Modern>> = OnceLock::new();
    ALL.get_or_init(|| {
        let classes = Key::of_classes();
        let Ok(Some(packages)) = classes.open(WITH_PARTS) else { return Vec::new() };
        let of = |package: String| {
            let folder = classes.text(&format!(r"{PACKAGES}\{package}"), "PackageRootFolder")?;
            let folder = Path::new(&folder);
            let manifest = folder.join("AppxManifest.xml");
            let is_small = fs::metadata(&manifest).is_ok_and(|details| details.len() <= LARGEST);
            let text = is_small.then(|| fs::read(&manifest).ok()).flatten()?;
            // A manifest that cannot be read has no commands for us.
            read(&text, package.split('_').next()?, folder).ok()
        };
        packages.names().into_iter().filter_map(of).flatten().collect()
    })
}

/// The commands in one manifest: `Verb`s inside of an `ItemType` inside of `FileExplorerContextMenus`, and those inside
/// of `CloudFilesContextMenus`.
fn read(manifest: &[u8], package: &str, folder: &Path) -> Result<Vec<Modern>> {
    let mut found = Vec::new();
    // SAFETY: all objects and texts live through the calls.
    unsafe {
        let mut reader = None;
        CreateXmlReader(&IXmlReader::IID, (&raw mut reader).cast(), None)?;
        let reader: IXmlReader = reader.ok_or_else(windows::core::Error::empty)?;
        reader.SetProperty(XmlReaderProperty_DtdProcessing.0 as u32, Some(DtdProcessing_Prohibit.0 as isize))?;
        reader.SetInput(&SHCreateMemStream(Some(manifest)).ok_or_else(windows::core::Error::empty)?)?;
        let mut kind = String::new();
        let mut node = XmlNodeType::default();
        // It ends with a code that is no error, and stops at the first real one.
        while reader.Read(Some(&mut node)).0 == 0 {
            if node != XmlNodeType_Element {
                continue;
            }
            match name(&reader)?.as_str() {
                // Older manifests have verbs of another sort below a `FileType`.
                "FileExplorerContextMenus" => kind.clear(),
                "CloudFilesContextMenus" => kind = CLOUD.into(),
                "ItemType" => kind = value(&reader, "Type").unwrap_or_default(),
                "Verb" if !kind.is_empty() => {
                    let class = value(&reader, "Clsid").and_then(|class| parse(&format!("{{{class}}}")));
                    let new = class.map(|class| Modern {
                        kind: kind.clone(),
                        class,
                        package: package.into(),
                        folder: folder.into(),
                    });
                    found.extend(new.filter(|new| !found.contains(new)));
                }
                "Extension" => kind.clear(),
                _ => {}
            }
        }
    }
    Ok(found)
}

/// # Safety
/// Only between two steps of the reader.
unsafe fn name(reader: &IXmlReader) -> Result<String> {
    let mut text = PCWSTR::null();
    // SAFETY: the reader keeps the text until the next step.
    unsafe {
        reader.GetLocalName(&mut text, None)?;
        Ok(text.to_hstring().to_string_lossy())
    }
}

/// The value of an attribute of this element.
///
/// # Safety
/// Only while the reader is at an element.
unsafe fn value(reader: &IXmlReader, wanted: &str) -> Option<String> {
    let mut found = None;
    // SAFETY: the reader keeps the text until the next step. Afterwards it is at the element again.
    unsafe {
        let mut has_more = reader.MoveToFirstAttribute().0 == 0;
        while has_more && found.is_none() {
            if name(reader).ok()? == wanted {
                let mut text = PCWSTR::null();
                reader.GetValue(&mut text, None).ok()?;
                found = Some(text.to_hstring().to_string_lossy());
            }
            has_more = reader.MoveToNextAttribute().0 == 0;
        }
        reader.MoveToElement().ok()?;
    }
    found
}

#[cfg(test)]
#[path = "../tests/unit/modern.rs"]
mod tests;
