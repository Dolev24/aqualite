//! Text with emojis in it. GDI draws all other text, but it only knows emojis as tiny grey outlines, so these go
//! through DirectWrite. It is loaded when the first emoji is drawn (see `build.rs`).
//! Not Direct2D: that is less code, but it took 8 MB and this takes a fraction.
use super::{draw::right_to_left, *};
use windows::{
    Win32::Graphics::DirectWrite::*,
    core::{BOOL, IUnknown, Ref, Result, implement},
};

struct Kit {
    write: IDWriteFactory2,
    gdi: IDWriteGdiInterop,
    params: IDWriteRenderingParams,
}

// never given back, because at the end of the program DirectWrite may be gone before this is
thread_local!(static KIT: Option<&'static Kit> = Kit::new().ok().map(|k| &*Box::leak(Box::new(k))));

/// Also true for other signs in these blocks, such as ★. DirectWrite knows which of them have colours.
pub(super) fn has_emoji(s: &str) -> bool {
    s.chars().any(|c| matches!(c, '\u{2300}'..='\u{23ff}' | '\u{2600}'..='\u{27bf}' | '\u{2b00}'..='\u{2bff}' | '\u{fe0f}' | '\u{1f000}'..='\u{1faff}'))
}

impl Kit {
    fn new() -> Result<Self> {
        unsafe {
            let write: IDWriteFactory2 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            Ok(Self { gdi: write.GetGdiInterop()?, params: write.CreateRenderingParams()?, write })
        }
    }

    /// The text in a GDI font, as wide as `w` at most, and the height of a line.
    fn layout(&self, dc: HDC, s: &str, font: HFONT, w: i32, flags: DRAW_TEXT_FORMAT) -> Result<(IDWriteTextLayout, i32)> {
        unsafe {
            let (mut f, mut line, mut name) = (LOGFONTW::default(), TEXTMETRICW::default(), [0; 64]);
            GetObjectW(font.into(), size_of::<LOGFONTW>() as i32, Some(&mut f as *mut _ as _));
            let old = SelectObject(dc, font.into());
            let _ = GetTextMetricsW(dc, &mut line);
            SelectObject(dc, old);
            let face = self.gdi.CreateFontFromLOGFONT(&f)?;
            face.GetFontFamily()?.GetFamilyNames()?.GetString(0, &mut name)?;
            let form = self.write.CreateTextFormat(PCWSTR(name.as_ptr()), None, face.GetWeight(), face.GetStyle(), face.GetStretch(), -f.lfHeight as f32, w!(""))?;
            // an emoji would move the letters otherwise
            form.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line.tmHeight as f32, line.tmAscent as f32)?;
            let rtl = right_to_left(s);
            if rtl {
                form.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)?;
            }
            form.SetTextAlignment(if flags.contains(DT_CENTER) {
                DWRITE_TEXT_ALIGNMENT_CENTER
            } else if flags.contains(DT_RIGHT) != rtl {
                DWRITE_TEXT_ALIGNMENT_TRAILING
            } else {
                DWRITE_TEXT_ALIGNMENT_LEADING
            })?;
            if !flags.contains(DT_WORDBREAK) {
                form.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            }
            if flags.contains(DT_END_ELLIPSIS) {
                let cut = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
                form.SetTrimming(&cut, &self.write.CreateEllipsisTrimmingSign(&form)?)?;
            }
            let wide: Vec<u16> = s.encode_utf16().collect();
            Ok((self.write.CreateGdiCompatibleTextLayout(&wide, &form, w as f32, line.tmHeight as f32, 1., None, false)?, line.tmHeight))
        }
    }

    fn draw(&'static self, dc: HDC, s: &str, font: HFONT, inks: &[u32], r: RECT, flags: DRAW_TEXT_FORMAT) -> Result<()> {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let (text, line) = self.layout(dc, s, font, w, flags)?;
        if flags.contains(DT_WORDBREAK) {
            unsafe { text.SetMaxHeight(h as f32)? }; // the dots come where this ends
        }
        let top = if flags.contains(DT_VCENTER) { (h - line) / 2 } else { 0 };
        unsafe {
            let to = self.gdi.CreateBitmapRenderTarget(Some(dc), w as u32, h.max(1) as u32)?;
            to.SetPixelsPerDip(1.)?; // everything is in pixels here
            BitBlt(to.GetMemoryDC(), 0, 0, w, h, Some(dc), r.left, r.top, SRCCOPY)?;
            let pen: IDWriteTextRenderer = Pen { kit: self, to: to.clone(), inks: inks.iter().map(|c| rgb(*c)).collect() }.into();
            text.Draw(None, &pen, 0., top as f32)?;
            BitBlt(dc, r.left, r.top, w, h, Some(to.GetMemoryDC()), 0, 0, SRCCOPY)
        }
    }
}

/// Puts what a layout asks for in a bitmap, emojis in their colours.
#[implement(IDWriteTextRenderer, Agile = false)]
struct Pen {
    kit: &'static Kit,
    to: IDWriteBitmapRenderTarget,
    inks: Vec<COLORREF>,
}

impl IDWritePixelSnapping_Impl for Pen_Impl {
    fn IsPixelSnappingDisabled(&self, _: *const core::ffi::c_void) -> Result<BOOL> {
        Ok(false.into())
    }

    fn GetCurrentTransform(&self, _: *const core::ffi::c_void, to: *mut DWRITE_MATRIX) -> Result<()> {
        unsafe { to.write(DWRITE_MATRIX { m11: 1., m22: 1., ..Default::default() }) };
        Ok(())
    }

    fn GetPixelsPerDip(&self, _: *const core::ffi::c_void) -> Result<f32> {
        Ok(1.)
    }
}

impl IDWriteTextRenderer_Impl for Pen_Impl {
    fn DrawGlyphRun(&self, _: *const core::ffi::c_void, x: f32, y: f32, mode: DWRITE_MEASURING_MODE, run: *const DWRITE_GLYPH_RUN, about: *const DWRITE_GLYPH_RUN_DESCRIPTION, _: Ref<IUnknown>) -> Result<()> {
        unsafe {
            let layers = || self.kit.write.TranslateColorGlyphRun(x, y, run, Some(about), mode, None, 0);
            let plain = || self.inks.iter().try_for_each(|c| self.to.DrawGlyphRun(x, y, mode, run, &self.kit.params, *c, None));
            // an error when nothing in it has colours
            let Ok(all) = layers() else { return plain() };
            // 🎵 and 🎶 are nearly black, which can't be seen on a dark theme
            let mut dark = self.inks.last().is_some_and(|c| c.0 & 0xff > 0x80);
            while dark && all.MoveNext()?.as_bool() {
                let c = (*all.GetCurrentRun()?).runColor;
                dark = c.r.max(c.g).max(c.b) < 0.35;
            }
            if dark {
                return plain();
            }
            let layers = layers()?;
            // shortcut: see-through layers are drawn solid (46 of 3487 emojis), blend them if one looks wrong
            while layers.MoveNext()?.as_bool() {
                let l = &*layers.GetCurrentRun()?;
                let part = |v: f32| (v * 255.).round() as u32;
                let color = match l.paletteIndex {
                    0xffff => *self.inks.last().unwrap(), // the colour of the text
                    _ => COLORREF(part(l.runColor.b) << 16 | part(l.runColor.g) << 8 | part(l.runColor.r)),
                };
                self.to.DrawGlyphRun(l.baselineOriginX, l.baselineOriginY, mode, &l.glyphRun, &self.kit.params, color, None)?;
            }
            Ok(())
        }
    }

    fn DrawUnderline(&self, _: *const core::ffi::c_void, _: f32, _: f32, _: *const DWRITE_UNDERLINE, _: Ref<IUnknown>) -> Result<()> {
        Ok(())
    }

    fn DrawStrikethrough(&self, _: *const core::ffi::c_void, _: f32, _: f32, _: *const DWRITE_STRIKETHROUGH, _: Ref<IUnknown>) -> Result<()> {
        Ok(())
    }

    /// The dots at the end of what doesn't fit.
    fn DrawInlineObject(&self, _: *const core::ffi::c_void, x: f32, y: f32, what: Ref<IDWriteInlineObject>, side: BOOL, rtl: BOOL, _: Ref<IUnknown>) -> Result<()> {
        unsafe { what.ok()?.Draw(None, &self.to_interface::<IDWriteTextRenderer>(), x, y, side.into(), rtl.into(), None) }
    }
}

/// Each of the `inks` goes over the one before. False when this PC can't, and then GDI does it.
pub(super) fn draw(dc: HDC, s: &str, font: HFONT, inks: &[u32], r: RECT, flags: DRAW_TEXT_FORMAT) -> bool {
    KIT.with(|k| k.is_some_and(|k| k.draw(dc, s, font, inks, r, flags).is_ok()))
}

pub(super) fn width(dc: HDC, s: &str, font: HFONT) -> Option<i32> {
    let mut size = DWRITE_TEXT_METRICS::default();
    unsafe { KIT.with(|k| *k)?.layout(dc, s, font, 0x7fff, DT_LEFT).ok()?.0.GetMetrics(&mut size).ok()? };
    Some(size.widthIncludingTrailingWhitespace.ceil() as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_emojis() {
        assert!(["🔥 Sale", "Done ✅", "I ❤️ NY", "🇮🇱", "1️⃣", "🫠"].into_iter().all(has_emoji));
        assert!(!["Inbox (3) - Gmail", "שלום", "日本語", "\u{e921}", "a – b … €", ""].into_iter().any(has_emoji));
    }

    #[test]
    fn wider_with_an_emoji() {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let font = CreateFontW(-12, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
            let (one, two) = (width(dc, "Fire 🔥", font).unwrap(), width(dc, "Fire 🔥🔥", font).unwrap());
            assert!(one > 30 && two > one + 10, "{one} {two}");
            let _ = (DeleteObject(font.into()), DeleteDC(dc));
        }
    }
}
