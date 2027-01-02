//! Attach only a reviewed raster. Source paths, compressed input, hidden
//! pixels and metadata are never added to the text or given to an agent.
use super::*;
use crate::lumen::decoder;
use gdk_pixbuf::{Colorspace, Pixbuf};
use review::Review;
use std::path::PathBuf;

pub(super) struct Attachment {
    preview: decoder::Pixels,
    png: glib::Bytes,
    width: i32,
    height: i32,
}

/// Only accept an opaque result from the editor. Re-create the PNG using
/// just fresh pixel bytes, excluding paths, metadata and undo history.
fn encode(
    bytes: glib::Bytes,
    width: i32,
    height: i32,
    stride: i32,
    alpha: bool,
) -> Option<Attachment> {
    if !(1..=16_384).contains(&width)
        || !(1..=16_384).contains(&height)
        || width * height > 24_000_000
    {
        return None;
    }
    let line = width * if alpha { 4 } else { 3 };
    if !(line..=line + 3).contains(&stride)
        || bytes.len() != ((height - 1) * stride + line) as usize
    {
        return None;
    }
    if alpha
        && bytes.chunks(stride as usize).any(|row| {
            row[..line as usize]
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[3] != 255)
        })
    {
        return None;
    }
    let image = Pixbuf::from_bytes(&bytes, Colorspace::Rgb, alpha, 8, width, height, stride);
    // Scaling a full-resolution screenshot also belongs on the worker.
    // Move only tightly packed preview pixels and encoded bytes to GTK.
    let scale = (192. / f64::from(width))
        .min(96. / f64::from(height))
        .min(1.);
    let thumbnail = image.scale_simple(
        ((f64::from(width) * scale) as i32).max(1),
        ((f64::from(height) * scale) as i32).max(1),
        gdk_pixbuf::InterpType::Bilinear,
    )?;
    let channels = thumbnail.n_channels();
    let line = (thumbnail.width() * channels) as usize;
    let mut data = Vec::with_capacity(line * thumbnail.height() as usize);
    for row in thumbnail
        .read_pixel_bytes()
        .chunks(thumbnail.rowstride() as usize)
    {
        data.extend_from_slice(row.get(..line)?);
    }
    let preview = decoder::Pixels {
        width: thumbnail.width(),
        height: thumbnail.height(),
        channels,
        data,
    };
    let png = image.save_to_bufferv("png", &[("compression", "3")]).ok()?;
    Some(Attachment {
        preview,
        png: glib::Bytes::from_owned(png),
        width,
        height,
    })
}

impl Review {
    pub(super) fn image(self: &Rc<Self>, desk: &Rc<Desk>, image: Option<Attachment>) {
        desk.png.take();
        for child in self.picture.children() {
            self.picture.remove(&child);
        }
        if let Some(Attachment {
            preview,
            png,
            width,
            height,
        }) = image
        {
            desk.png.replace(Some(png));
            let thumb = gtk::Image::from_pixbuf(Some(&decoder::pixbuf(preview)));
            thumb.set_widget_name("support-image");
            ui::accessible_name(&thumb, tr("Reviewed image"));
            let hint = tr("{w} × {h} pixels. Copy the image separately and paste it into the issue. Assistant and Codex receive only the reviewed text.")
                .replace("{w}", &width.to_string()).replace("{h}", &height.to_string());
            let top = row();
            top.add(&thumb);
            top.pack_start(&ui::paragraph(&hint, "pref-help"), true, true, 0);
            self.picture.add(&top);
            let controls = row();
            controls.set_homogeneous(true);
            let copy = action("support-copy-image", "Copy Image", false);
            let remove = action("support-remove-image", "Remove Image", false);
            controls.pack_start(&copy, true, true, 0);
            controls.pack_start(&remove, true, true, 0);
            self.picture.add(&controls);
            copy.connect_clicked(
                glib::clone!(@weak self as review, @weak desk => move |button| {
                    if !desk.ready(button) { return; }
                    let Some(png) = desk.png.borrow().clone() else { return };
                    review.message(if field::copy(png, true) {
                        "Reviewed image copied. The clipboard now holds the image only."
                    } else { "Could not copy to the clipboard." });
                }),
            );
            remove.connect_clicked(glib::clone!(@weak self as review, @weak desk => move |button| {
                if !desk.ready(button) { return; }
                review.image(&desk, None);
                review.message("Image removed from this draft. Existing clipboard copies are unchanged.");
            }));
            self.picture.show_all();
            if desk.ready(&copy) {
                copy.grab_focus();
            }
        } else {
            let add = action("support-add-image", "Add Screenshot", false);
            let controls = row();
            controls.add(&add);
            controls.pack_start(
                &note("Optional. Pick a PNG to crop or redact before copying."),
                true,
                true,
                0,
            );
            self.picture.add(&controls);
            add.connect_clicked(
                glib::clone!(@weak self as review, @weak desk => move |button| {
                    if desk.ready(button) { review.pick(&desk, button); }
                }),
            );
            self.picture.show_all();
            if desk.ready(&add) {
                add.grab_focus();
            }
        }
    }

    fn pick(self: &Rc<Self>, desk: &Rc<Desk>, add: &gtk::Button) {
        let pictures = glib::user_special_dir(glib::UserDirectory::Pictures)
            .unwrap_or_else(|| glib::home_dir().join("Pictures"));
        let screenshots = pictures.join("Screenshots");
        let folder = if screenshots.is_dir() {
            screenshots
        } else {
            pictures
        };
        let selected = desk.pending();
        let prior = desk.body.children();
        for widget in &prior {
            widget.set_no_show_all(true);
            widget.hide();
        }
        let picker = ui::picker::browser(
            ui::picker::Kind::LocalFile {
                title: tr("Choose a Screenshot"),
                patterns: &["*.[Pp][Nn][Gg]"],
            },
            folder,
            glib::clone!(@weak self as review, @weak desk, @weak add => move |path| {
                if !desk.finish(&selected) { return; }
                for widget in desk.body.children() {
                    if widget.widget_name() == "aster-file-picker" {
                        let current = desk.ready(&widget);
                        desk.body.remove(&widget);
                        for w in &prior {
                            w.set_no_show_all(false);
                            w.show();
                        }
                        if current && desk.ready(&add) {
                            add.grab_focus();
                            if let Some(path) = path { review.decode(&desk, path); }
                        }
                        return;
                    }
                }
            }),
        );
        // The shared picker reserves a taller viewport in Settings.
        // Keep the header and path reachable at the tool minimum height.
        for item in picker.children() {
            if item.is::<gtk::ScrolledWindow>() {
                item.set_height_request(130);
            }
        }
        desk.body.pack_start(&picker, true, true, 0);
        picker.show_all();
    }

    fn decode(self: &Rc<Self>, desk: &Rc<Desk>, path: PathBuf) {
        let cancel = decoder::Cancel::default();
        let job = desk.pending();
        desk.decoding.replace(Some(cancel.clone()));
        self.picture.set_sensitive(false);
        self.message("Opening the selected PNG for review…");
        let target = Rc::downgrade(self);
        let owner = Rc::downgrade(desk);
        glib::spawn_future_local(async move {
            let result =
                gio::spawn_blocking(move || decoder::attachment_pixels(&path, &cancel)).await;
            let (Some(desk), Some(review)) = (owner.upgrade(), target.upgrade()) else {
                return;
            };
            if !desk.finish(&job) {
                return;
            }
            desk.decoding.take();
            review.picture.set_sensitive(true);
            let Ok(Ok(frame)) = result else {
                review.message("Choose a readable PNG up to 24 megapixels and 64 MiB. Image review needs FFmpeg and Bubblewrap.");
                return;
            };
            if !desk.ready(&review.picture) {
                review.message("Open the image again with this draft in front.");
                return;
            }
            let Some(parent) = desk
                .body
                .toplevel()
                .and_then(|w| w.downcast::<gtk::Window>().ok())
            else {
                return;
            };
            review.status.hide();
            let job = desk.pending();
            let child = crate::lumen::review_attachment(
                &parent,
                frame.width as u32,
                frame.height as u32,
                frame.data,
                glib::clone!(@weak desk, @weak review => move |result| {
                    if !desk.finish(&job) { return; }
                    desk.child.take();
                    if let Some(approved) = result { review.accept(&desk, approved); }
                }),
            );
            desk.child.replace(Some(child));
        });
    }

    fn accept(self: &Rc<Self>, desk: &Rc<Desk>, approved: Pixbuf) {
        let (width, height) = (approved.width(), approved.height());
        let stride = approved.rowstride();
        let alpha = approved.has_alpha();
        let bytes = approved.read_pixel_bytes();
        self.message("Preparing the reviewed image…");
        self.picture.set_sensitive(false);
        let job = desk.pending();
        let target = Rc::downgrade(self);
        let owner = Rc::downgrade(desk);
        glib::spawn_future_local(async move {
            let result =
                gio::spawn_blocking(move || encode(bytes, width, height, stride, alpha)).await;
            let (Some(desk), Some(review)) = (owner.upgrade(), target.upgrade()) else {
                return;
            };
            if !desk.finish(&job) {
                return;
            }
            review.picture.set_sensitive(true);
            if let Ok(Some(image)) = result {
                review.image(&desk, Some(image));
                review.message("Image ready. Copy it separately if you want to share it.");
            } else {
                review.message("Could not prepare this screenshot.");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumbnails_exclude_padding_and_fit_the_report() {
        let padded = glib::Bytes::from_owned(vec![25, 26, 27, 99, 28, 29, 30]);
        let result = encode(padded, 1, 2, 4, false).unwrap();
        assert_eq!(result.preview.data, vec![25, 26, 27, 28, 29, 30]);
        let wide = glib::Bytes::from_owned(vec![255; 384 * 128 * 4]);
        let result = encode(wide, 384, 128, 384 * 4, true).unwrap();
        assert_eq!((result.preview.width, result.preview.height), (192, 64));
    }

    #[test]
    fn image_output_is_a_fresh_opaque_png_with_strict_bounds() {
        let valid = glib::Bytes::from_owned(vec![42, 77, 211, 255]);
        let result = encode(valid.clone(), 1, 1, 4, true).unwrap();
        assert_eq!(result.preview.data.as_slice(), valid.as_ref());
        assert!(result.png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(encode(valid.clone(), 0, 1, 4, true).is_none());
        assert!(encode(valid.clone(), 8192, 8192, 4, true).is_none());
        assert!(encode(valid.clone(), 1, 1, 3, true).is_none());
        assert!(encode(valid, 1, 4, 4, true).is_none());
        assert!(encode(glib::Bytes::from_owned(vec![1, 2, 3, 0]), 1, 1, 4, true).is_none());
    }
}
