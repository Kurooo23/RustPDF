//! Real PDF encryption: Standard Security Handler, V=2 / R=3, 128-bit RC4
//! (ISO 32000-1 §7.6.3, algorithms 1, 2, 3 and 5).
//!
//! Every string and stream in the document is encrypted with a per-object key,
//! so the file cannot be opened without the user password in any compliant
//! reader (Acrobat, Chrome, Edge, PDFium, Foxit, ...).
//!
//! Honest note: RC4-128 is what "Acrobat 5 compatible" encryption uses. It is
//! widely supported but weaker than AES-256. No audited AES implementation is
//! available offline in this project, and hand-rolling AES is worse than using
//! a well-specified standard scheme.

use lopdf::{Dictionary, Document, Object, ObjectId, StringFormat};
use md5::{Digest, Md5};

const PAD_BYTES: [u8; 32] = [
    0x28, 0xBF, 0x4E, 0x5E, 0x4E, 0x75, 0x8A, 0x41, 0x64, 0x00, 0x4E, 0x56, 0xFF, 0xFA, 0x01, 0x08,
    0x2E, 0x2E, 0x00, 0xB6, 0xD0, 0x68, 0x3E, 0x80, 0x2F, 0x0C, 0xA9, 0xFE, 0x64, 0x53, 0x69, 0x7A,
];

const KEY_LEN: usize = 16; // 128-bit

/// What the user (not the owner) is allowed to do with the protected file.
#[derive(Debug, Clone, Copy)]
pub struct Permissions {
    pub print: bool,
    pub modify: bool,
    pub copy: bool,
    pub annotate: bool,
}

impl Default for Permissions {
    fn default() -> Self {
        Self { print: true, modify: true, copy: true, annotate: true }
    }
}

impl Permissions {
    /// Builds the /P value (ISO 32000-1 Table 22, revision 3).
    pub fn to_p_value(self) -> i32 {
        // Bits 7-8 and 13-32 must be 1; bits 1-2 must be 0.
        let mut p: u32 = 0xFFFF_F0C0;
        if self.print {
            p |= 1 << 2; // bit 3: print
            p |= 1 << 11; // bit 12: high quality print
        }
        if self.modify {
            p |= 1 << 3; // bit 4: modify contents
            p |= 1 << 10; // bit 11: assemble document
        }
        if self.copy {
            p |= 1 << 4; // bit 5: copy / extract
            p |= 1 << 9; // bit 10: extract for accessibility
        }
        if self.annotate {
            p |= 1 << 5; // bit 6: annotations
            p |= 1 << 8; // bit 9: fill forms
        }
        p as i32
    }

    pub fn from_p_value(p: i64) -> Self {
        let p = p as u32;
        Self {
            print: p & (1 << 2) != 0,
            modify: p & (1 << 3) != 0,
            copy: p & (1 << 4) != 0,
            annotate: p & (1 << 5) != 0,
        }
    }
}

/// Minimal RC4 stream cipher (symmetric: encrypt == decrypt).
fn rc4(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut s: [u8; 256] = [0; 256];
    for (i, v) in s.iter_mut().enumerate() {
        *v = i as u8;
    }
    let mut j: u8 = 0;
    for i in 0..256 {
        j = j.wrapping_add(s[i]).wrapping_add(key[i % key.len()]);
        s.swap(i, j as usize);
    }
    let (mut i, mut j) = (0u8, 0u8);
    data.iter()
        .map(|&b| {
            i = i.wrapping_add(1);
            j = j.wrapping_add(s[i as usize]);
            s.swap(i as usize, j as usize);
            let k = s[(s[i as usize].wrapping_add(s[j as usize])) as usize];
            b ^ k
        })
        .collect()
}

fn md5(parts: &[&[u8]]) -> [u8; 16] {
    let mut h = Md5::new();
    for p in parts {
        h.update(p);
    }
    h.finalize().into()
}

fn pad_password(pw: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    let n = pw.len().min(32);
    out[..n].copy_from_slice(&pw[..n]);
    out[n..].copy_from_slice(&PAD_BYTES[..32 - n]);
    out
}

/// Converts a password typed in the UI to bytes. PDF R3 passwords are
/// PDFDocEncoding; Latin-1 is the practical common subset.
fn password_bytes(pw: &str) -> Vec<u8> {
    pw.chars().map(|c| if (c as u32) < 256 { c as u32 as u8 } else { b'?' }).collect()
}

/// Algorithm 3: the /O entry.
fn compute_owner_value(owner_pw: &[u8], user_pw: &[u8]) -> Vec<u8> {
    let src = if owner_pw.is_empty() { user_pw } else { owner_pw };
    let mut hash = md5(&[&pad_password(src)]);
    for _ in 0..50 {
        hash = md5(&[&hash[..KEY_LEN]]);
    }
    let key = &hash[..KEY_LEN];
    let mut result = rc4(key, &pad_password(user_pw));
    for i in 1..=19u8 {
        let k: Vec<u8> = key.iter().map(|b| b ^ i).collect();
        result = rc4(&k, &result);
    }
    result
}

/// Algorithm 2: the file encryption key.
fn compute_file_key(user_pw: &[u8], o_value: &[u8], p: i32, id0: &[u8]) -> Vec<u8> {
    let p_bytes = p.to_le_bytes();
    let mut hash = md5(&[&pad_password(user_pw), o_value, &p_bytes, id0]);
    for _ in 0..50 {
        hash = md5(&[&hash[..KEY_LEN]]);
    }
    hash[..KEY_LEN].to_vec()
}

/// Algorithm 5: the /U entry (revision 3).
fn compute_user_value(file_key: &[u8], id0: &[u8]) -> Vec<u8> {
    let hash = md5(&[&PAD_BYTES, id0]);
    let mut result = rc4(file_key, &hash);
    for i in 1..=19u8 {
        let k: Vec<u8> = file_key.iter().map(|b| b ^ i).collect();
        result = rc4(&k, &result);
    }
    result.extend_from_slice(&[0u8; 16]);
    result
}

/// Algorithm 1: per-object key.
fn object_key(file_key: &[u8], id: ObjectId) -> Vec<u8> {
    let num = id.0.to_le_bytes();
    let gen = id.1.to_le_bytes();
    let hash = md5(&[file_key, &num[..3], &gen[..2]]);
    hash[..(file_key.len() + 5).min(16)].to_vec()
}

fn encrypt_strings_in(obj: &mut Object, key: &[u8]) {
    match obj {
        Object::String(bytes, fmt) => {
            *bytes = rc4(key, bytes);
            *fmt = StringFormat::Hexadecimal;
        }
        Object::Array(arr) => arr.iter_mut().for_each(|o| encrypt_strings_in(o, key)),
        Object::Dictionary(dict) => dict.iter_mut().for_each(|(_, o)| encrypt_strings_in(o, key)),
        Object::Stream(stream) => {
            stream.dict.iter_mut().for_each(|(_, o)| encrypt_strings_in(o, key));
            let enc = rc4(key, &stream.content);
            stream.set_content(enc);
        }
        _ => {}
    }
}

/// Encrypts `doc` in place. The document must not already be encrypted
/// (decrypt it first). Call this as the very last step before saving.
pub fn encrypt_document(
    doc: &mut Document,
    user_password: &str,
    owner_password: &str,
    permissions: Permissions,
) -> Result<(), String> {
    if doc.trailer.get(b"Encrypt").is_ok() {
        return Err("Dokumen masih terenkripsi; dekripsi dulu sebelum mengenkripsi ulang".into());
    }

    // Object and xref streams are already expanded by lopdf's reader and are
    // rewritten by the writer, so drop any left-over containers.
    let containers: Vec<ObjectId> = doc
        .objects
        .iter()
        .filter(|(_, o)| matches!(o.type_name(), Ok("ObjStm") | Ok("XRef")))
        .map(|(id, _)| *id)
        .collect();
    for id in containers {
        doc.objects.remove(&id);
    }

    let user_pw = password_bytes(user_password);
    let owner_pw = if owner_password.is_empty() {
        // Unknown owner password: use a random one so nobody gets owner rights.
        uuid::Uuid::new_v4().simple().to_string().into_bytes()
    } else {
        password_bytes(owner_password)
    };

    // A fresh file identifier (required by the key derivation).
    let id0 = uuid::Uuid::new_v4().as_bytes().to_vec();
    let id1 = uuid::Uuid::new_v4().as_bytes().to_vec();

    let p = permissions.to_p_value();
    let o_value = compute_owner_value(&owner_pw, &user_pw);
    let file_key = compute_file_key(&user_pw, &o_value, p, &id0);
    let u_value = compute_user_value(&file_key, &id0);

    // Encrypt every object (strings + streams).
    for (&id, obj) in doc.objects.iter_mut() {
        let key = object_key(&file_key, id);
        encrypt_strings_in(obj, &key);
    }

    let mut enc = Dictionary::new();
    enc.set("Filter", Object::Name(b"Standard".to_vec()));
    enc.set("V", Object::Integer(2));
    enc.set("R", Object::Integer(3));
    enc.set("Length", Object::Integer(128));
    enc.set("O", Object::String(o_value, StringFormat::Hexadecimal));
    enc.set("U", Object::String(u_value, StringFormat::Hexadecimal));
    enc.set("P", Object::Integer(p as i64));
    let enc_id = doc.add_object(Object::Dictionary(enc));

    doc.trailer.set("Encrypt", Object::Reference(enc_id));
    doc.trailer.set(
        "ID",
        Object::Array(vec![
            Object::String(id0, StringFormat::Hexadecimal),
            Object::String(id1, StringFormat::Hexadecimal),
        ]),
    );
    Ok(())
}

/// Reads the permission flags of an encrypted document, if any.
#[allow(dead_code)]
pub fn read_permissions(doc: &Document) -> Option<Permissions> {
    let dict = doc.get_encrypted().ok()?;
    let p = dict.get(b"P").ok()?.as_i64().ok()?;
    Some(Permissions::from_p_value(p))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{dictionary, Stream};

    fn sample_doc() -> Document {
        let mut doc = Document::with_version("1.7");
        let pages_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        });
        let content = b"BT /F1 24 Tf 72 720 Td (Rahasia negara) Tj ET".to_vec();
        let content_id = doc.add_object(Stream::new(dictionary! {}, content));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
            "Contents" => content_id,
            "Resources" => dictionary! { "Font" => dictionary! { "F1" => font_id } },
        });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages", "Kids" => vec![page_id.into()], "Count" => 1,
            }),
        );
        let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog_id);
        doc
    }

    #[test]
    fn rc4_known_vector() {
        // RFC 6229-style sanity check: "Key" / "Plaintext" -> BBF316E8D940AF0AD3
        let out = rc4(b"Key", b"Plaintext");
        assert_eq!(out, vec![0xBB, 0xF3, 0x16, 0xE8, 0xD9, 0x40, 0xAF, 0x0A, 0xD3]);
    }

    #[test]
    fn encrypted_file_round_trips_with_lopdf() {
        let mut doc = sample_doc();
        encrypt_document(&mut doc, "rahasia123", "pemilik", Permissions::default()).unwrap();
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();

        // Plain text must not be visible in the encrypted file.
        let hay = String::from_utf8_lossy(&bytes);
        assert!(!hay.contains("Rahasia negara"));

        // Wrong password is rejected, right password decrypts.
        let mut wrong = Document::load_mem(&bytes).unwrap();
        assert!(wrong.decrypt("salah").is_err());

        let mut reloaded = Document::load_mem(&bytes).unwrap();
        assert!(reloaded.is_encrypted());
        reloaded.decrypt("rahasia123").unwrap();
        let text = reloaded.extract_text(&[1]).unwrap();
        assert!(text.contains("Rahasia negara"), "got: {text}");
    }

    #[test]
    fn permissions_round_trip() {
        let p = Permissions { print: false, modify: true, copy: false, annotate: true };
        let back = Permissions::from_p_value(p.to_p_value() as i64);
        assert!(!back.print && back.modify && !back.copy && back.annotate);
    }
}
