//! Take out of a picture what it says about where, when and with what it was made. The picture itself stays as it
//! is, bit for bit. Knows JPEG and PNG.

pub fn clean(file: &[u8]) -> Option<Vec<u8>> {
    if file.starts_with(&[0xff, 0xd8, 0xff]) { jpeg(file) } else if file.starts_with(b"\x89PNG\r\n\x1a\n") { png(file) } else { None }
}

fn jpeg(file: &[u8]) -> Option<Vec<u8>> {
    let (mut out, mut at) = (file[..2].to_vec(), 2);
    loop {
        let (mark, size) = (*file.get(at + 1)?, u16::from_be_bytes([*file.get(at + 2)?, *file.get(at + 3)?]) as usize);
        if file[at] != 0xff || size < 2 {
            return None;
        }
        let part = file.get(at..at + 2 + size)?;
        match mark {
            // the picture itself. Some cameras hang a second one behind it, with notes of its own
            0xda => {
                let end = file[at..].windows(2).position(|w| w == [0xff, 0xd9]).map_or(file.len(), |n| at + n + 2);
                let rest = file.len() > end && !progressive(&out);
                out.extend(&file[at..if rest { end } else { file.len() }]);
                return Some(out);
            }
            0xe1 => {
                // which way up it is has to stay
                if let Some(turn) = turned(&part[4..]).filter(|t| (2..=8).contains(t)) {
                    out.extend(b"\xff\xe1\x00\x22Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0");
                    out.extend([turn as u8, 0, 0, 0, 0, 0, 0]);
                }
            }
            // colours (ICC, Adobe) and the plain header
            0xe0 | 0xe2 | 0xee if !part[4..].starts_with(b"MPF\0") => out.extend(part),
            0xe0..=0xef | 0xfe => {}
            _ => out.extend(part),
        }
        at += 2 + size;
    }
}

/// These have several parts, each with an end that isn't the end of the file.
fn progressive(head: &[u8]) -> bool {
    head.windows(2).any(|w| w == [0xff, 0xc2])
}

/// The orientation in EXIF data.
fn turned(exif: &[u8]) -> Option<u16> {
    let t = exif.strip_prefix(b"Exif\0\0")?;
    let big = t.starts_with(b"MM");
    let short = |at: usize| Some(if big { u16::from_be_bytes([*t.get(at)?, *t.get(at + 1)?]) } else { u16::from_le_bytes([*t.get(at)?, *t.get(at + 1)?]) });
    let long = |at: usize| Some(if big { (short(at)? as usize) << 16 | short(at + 2)? as usize } else { (short(at + 2)? as usize) << 16 | short(at)? as usize });
    let first = long(4)?;
    (0..short(first)? as usize).map(|i| first + 2 + i * 12).find(|at| short(*at) == Some(0x112)).and_then(|at| short(at + 8))
}

fn png(file: &[u8]) -> Option<Vec<u8>> {
    let (mut out, mut at) = (file[..8].to_vec(), 8);
    while at < file.len() {
        let size = u32::from_be_bytes(file.get(at..at + 4)?.try_into().ok()?) as usize;
        let part = file.get(at..at.checked_add(size)?.checked_add(12)?)?;
        if !matches!(&part[4..8], b"tEXt" | b"zTXt" | b"iTXt" | b"eXIf" | b"tIME") {
            out.extend(part);
        }
        if &part[4..8] == b"IEND" {
            break;
        }
        at += size + 12;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_notes_out() {
        let part = |mark: u8, body: &[u8]| [&[0xff, mark][..], &(body.len() as u16 + 2).to_be_bytes(), body].concat();
        // little endian, with the place it was made and an orientation of 6
        let exif = [b"Exif\0\0II\x2a\0\x08\0\0\0\x02\0".as_slice(), b"\x0f\x01\x02\0\x04\0\0\0ACME", b"\x12\x01\x03\0\x01\0\0\0\x06\0\0\0", &[0; 4]].concat();
        let photo = |exif: &[u8]| [&[0xff, 0xd8][..], &part(0xe0, b"JFIF\0"), &part(0xe1, exif), &part(0xfe, b"SECRET"), &part(0xdb, b"table"), &part(0xda, b"x"), b"data\xff\xd9", b"SECOND"].concat();
        let out = clean(&photo(&exif)).unwrap();
        let has = |w: &[u8]| out.windows(w.len()).any(|x| x == w);
        assert!(has(b"JFIF") && has(b"table") && has(b"data") && !has(b"ACME") && !has(b"SECRET") && !has(b"SECOND"));
        let at = out.windows(4).position(|w| w == b"Exif").unwrap();
        assert_eq!((turned(&out[at..]), u16::from_be_bytes([out[at - 2], out[at - 1]])), (Some(6), 34));
        assert_eq!(clean(&out).unwrap(), out);
        // cut off anywhere, it must not panic
        (0..photo(&exif).len()).for_each(|n| drop(clean(&photo(&exif)[..n])));

        let chunk = |name: &[u8], body: &[u8]| [&(body.len() as u32).to_be_bytes()[..], name, body, &[0; 4]].concat();
        let p = [b"\x89PNG\r\n\x1a\n".as_slice(), &chunk(b"IHDR", b"1234"), &chunk(b"tEXt", b"who"), &chunk(b"IDAT", b"pic"), &chunk(b"IEND", b""), b"tail"].concat();
        let want = [b"\x89PNG\r\n\x1a\n".as_slice(), &chunk(b"IHDR", b"1234"), &chunk(b"IDAT", b"pic"), &chunk(b"IEND", b"")].concat();
        assert_eq!(clean(&p), Some(want));
        (0..p.len()).for_each(|n| drop(clean(&p[..n])));
        assert_eq!(clean(b"GIF89a"), None);
    }
}
