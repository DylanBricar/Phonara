//! What the user had on the clipboard before a paste borrows it.

use log::info;
use tauri::image::Image;
use tauri::AppHandle;
use tauri_plugin_clipboard_manager::ClipboardExt;

pub(crate) struct ClipboardSnapshot {
    /// Every item in every format: copied files, rich text and the "concealed"
    /// marks of password managers survive, which plain text would lose.
    #[cfg(target_os = "macos")]
    items: Option<macos::PasteboardItems>,
    text: Option<String>,
    image: Option<Image<'static>>,
}

impl ClipboardSnapshot {
    pub(crate) fn capture(app: &AppHandle) -> Self {
        #[cfg(target_os = "macos")]
        if let Some(items) =
            macos::PasteboardItems::read(&objc2_app_kit::NSPasteboard::generalPasteboard())
        {
            return Self {
                items: Some(items),
                // Writing the items back clears the clipboard first: the text
                // is what remains if that write is refused.
                text: read_text(app),
                image: None,
            };
        }

        let clipboard = app.clipboard();
        let text = read_text(app);
        // Reading an image decodes the whole bitmap, so only look for one when
        // there is no text to restore.
        let image = if text.is_none() {
            clipboard.read_image().ok().map(|image| image.to_owned())
        } else {
            None
        };
        Self {
            #[cfg(target_os = "macos")]
            items: None,
            text,
            image,
        }
    }

    pub(crate) fn restore(&self, app: &AppHandle) {
        #[cfg(target_os = "macos")]
        if let Some(items) = &self.items {
            if items.write(&objc2_app_kit::NSPasteboard::generalPasteboard()) {
                return;
            }
            log::warn!("Failed to restore the previous clipboard items");
        }

        let clipboard = app.clipboard();
        if let Some(text) = &self.text {
            // Same tool as the paste: on Wayland the plugin may not replace what
            // wl-copy wrote.
            if let Err(error) = crate::clipboard::write_text_to_clipboard(app, text) {
                log::warn!("Failed to restore the previous clipboard text: {error}");
            }
        } else if let Some(image) = &self.image {
            info!("Restoring image to clipboard");
            let _ = clipboard.write_image(image);
        } else {
            // Nothing restorable: do not leave the transcription behind.
            let _ = clipboard.clear();
        }
    }
}

fn read_text(app: &AppHandle) -> Option<String> {
    app.clipboard()
        .read_text()
        .ok()
        .filter(|text| !text.is_empty())
}

#[cfg(target_os = "macos")]
mod macos {
    use objc2::runtime::ProtocolObject;
    use objc2_app_kit::{NSPasteboard, NSPasteboardItem, NSPasteboardWriting};
    use objc2_foundation::{NSArray, NSData, NSString};
    use std::time::{Duration, Instant};

    const MAX_SNAPSHOT_BYTES: usize = 64 * 1024 * 1024;
    /// Some applications render a format only when it is read. Give up on a
    /// full copy rather than delay the paste.
    const SNAPSHOT_BUDGET: Duration = Duration::from_millis(500);

    struct Format {
        type_name: String,
        data: Vec<u8>,
    }

    pub(super) struct PasteboardItems(Vec<Vec<Format>>);

    impl PasteboardItems {
        /// `None` when there is nothing to copy or it is too large or slow.
        pub(super) fn read(pasteboard: &NSPasteboard) -> Option<Self> {
            let started = Instant::now();
            let mut size = 0;
            let mut items = Vec::new();
            for item in pasteboard.pasteboardItems()?.iter() {
                let mut formats = Vec::new();
                for type_name in item.types().iter() {
                    let Some(data) = item.dataForType(&type_name) else {
                        continue;
                    };
                    size += data.length();
                    if size > MAX_SNAPSHOT_BYTES || started.elapsed() > SNAPSHOT_BUDGET {
                        return None;
                    }
                    formats.push(Format {
                        type_name: type_name.to_string(),
                        data: data.to_vec(),
                    });
                }
                if !formats.is_empty() {
                    items.push(formats);
                }
            }
            (!items.is_empty()).then_some(Self(items))
        }

        pub(super) fn write(&self, pasteboard: &NSPasteboard) -> bool {
            let items: Vec<_> = self
                .0
                .iter()
                .map(|formats| {
                    let item = NSPasteboardItem::new();
                    for format in formats {
                        item.setData_forType(
                            &NSData::with_bytes(&format.data),
                            &NSString::from_str(&format.type_name),
                        );
                    }
                    ProtocolObject::<dyn NSPasteboardWriting>::from_retained(item)
                })
                .collect();
            pasteboard.clearContents();
            pasteboard.writeObjects(&NSArray::from_retained_slice(&items))
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// A private pasteboard: the user's clipboard is never touched.
        fn private_pasteboard() -> objc2::rc::Retained<NSPasteboard> {
            NSPasteboard::pasteboardWithUniqueName()
        }

        #[test]
        fn several_items_and_formats_survive_a_paste() {
            let pasteboard = private_pasteboard();
            let original = PasteboardItems(vec![
                vec![
                    Format {
                        type_name: "public.file-url".to_string(),
                        data: b"file:///tmp/a.txt".to_vec(),
                    },
                    Format {
                        type_name: "public.utf8-plain-text".to_string(),
                        data: b"a.txt".to_vec(),
                    },
                ],
                vec![Format {
                    type_name: "public.file-url".to_string(),
                    data: b"file:///tmp/b.txt".to_vec(),
                }],
            ]);
            assert!(original.write(&pasteboard));
            let saved = PasteboardItems::read(&pasteboard).expect("read the items");

            pasteboard.clearContents();
            assert!(saved.write(&pasteboard));

            let restored = PasteboardItems::read(&pasteboard).expect("read them again");
            assert_eq!(restored.0.len(), 2);
            for (expected, actual) in original.0.iter().flatten().zip(restored.0.iter().flatten()) {
                assert_eq!(expected.type_name, actual.type_name);
                assert_eq!(expected.data, actual.data);
            }
        }

        #[test]
        fn an_empty_pasteboard_has_nothing_to_restore() {
            let pasteboard = private_pasteboard();
            pasteboard.clearContents();
            assert!(PasteboardItems::read(&pasteboard).is_none());
        }
    }
}
