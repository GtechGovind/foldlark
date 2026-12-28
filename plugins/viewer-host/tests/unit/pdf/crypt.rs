use super::*;
use crate::{pdf::Pdf, samples, stream::Input};

const ID: &[u8] = b"0123456789abcdef";
const RIGHTS: i32 = -4;

fn hex(bytes: &[u8]) -> String {
    let digits: String = bytes.iter().map(|byte| format!("{byte:02X}")).collect();
    format!("<{digits}>")
}

/// A file with the word `secret`, opened with `user` or `owner`.
fn protected(revision: i64, user: &str, owner: &str) -> Vec<u8> {
    let (facts, crypt) = if revision >= 5 { new_way(revision, user, owner) } else { old_way(revision, user, owner) };
    let mut objects = samples::pages(&["BT /F1 12 Tf 20 50 Td (secret) Tj ET"]);
    let text = b"BT /F1 12 Tf 20 50 Td (secret) Tj ET";
    let hidden = match crypt.cipher {
        Cipher::Rc4 => crypt.open(text, 5, 0),
        _ => {
            let key = if crypt.cipher == Cipher::Aes128 {
                md5(&[&crypt.key, &[5, 0, 0, 0, 0][..], b"sAlT"].concat())
            } else {
                crypt.key.clone()
            };
            let added = BLOCK - text.len() % BLOCK;
            let filled = [&text[..], &vec![added as u8; added]].concat();
            [vec![7; BLOCK], aes(&key, &[7; BLOCK], &filled, true).unwrap()].concat()
        }
    };
    objects[4] = samples::stream("", &hidden);
    objects.push(facts.into_bytes());
    samples::pdf_of(&objects, &format!("/Encrypt 6 0 R/ID[{0}{0}]", hex(ID)))
}

fn old_way(revision: i64, user: &str, owner: &str) -> (String, Crypt) {
    let size = if revision == 2 { 5 } else { 16 };
    let mut key = md5(&padded(owner.as_bytes()));
    if revision >= 3 {
        (0..50).for_each(|_| key = md5(&key));
    }
    key.truncate(size);
    let mut hidden = padded(user.as_bytes());
    for round in 0..if revision >= 3 { 20 } else { 1 } {
        hidden = rc4(&key.iter().map(|byte| byte ^ round).collect::<Vec<_>>(), &hidden);
    }
    // The proof is what the key makes of the padding, so any key gives itself away with an empty proof.
    let mut old = Old { owner: &hidden, user: &[], id: ID, rights: RIGHTS as u32, revision, size, hides_facts: true };
    let mut all = padded(user.as_bytes());
    all.extend(&hidden);
    all.extend(old.rights.to_le_bytes());
    all.extend(ID);
    let mut key = md5(&all);
    if revision >= 3 {
        (0..50).for_each(|_| key = md5(&key[..size]));
    }
    key.truncate(size);
    let mut proof = if revision >= 3 { md5(&[&PADDING, ID].concat()) } else { PADDING.to_vec() };
    for round in 0..if revision >= 3 { 20 } else { 1 } {
        proof = rc4(&key.iter().map(|byte| byte ^ round).collect::<Vec<_>>(), &proof);
    }
    proof.resize(32, 0);
    old.user = &proof;
    assert_eq!(old.key(user.as_bytes()).unwrap(), key);
    let (version, more) = match revision {
        2 => (1, ""),
        3 => (2, "/Length 128"),
        _ => (4, "/Length 128/StmF/StdCF/StrF/StdCF/CF<</StdCF<</CFM/AESV2/AuthEvent/DocOpen/Length 16>>>>"),
    };
    let (owner, user) = (hex(&hidden), hex(&proof));
    let facts = format!("<</Filter/Standard/V {version}/R {revision}/P {RIGHTS}/O{owner}/U{user}{more}>>");
    (facts, Crypt { key, cipher: if revision == 4 { Cipher::Aes128 } else { Cipher::Rc4 } })
}

fn new_way(revision: i64, user: &str, owner: &str) -> (String, Crypt) {
    let key: Vec<u8> = (0..32).collect();
    let make = |password: &str, more: &[u8]| {
        let (check, salt) = (b"checking", b"saltsalt");
        let proof = [&hash_256(password.as_bytes(), check, more, revision).unwrap()[..], check, salt].concat();
        let wrap = hash_256(password.as_bytes(), salt, more, revision).unwrap();
        (proof, aes(&wrap, &[0; BLOCK], &key, true).unwrap())
    };
    let user = make(user, &[]);
    let owner = make(owner, &user.0);
    let mut rights = [&RIGHTS.to_le_bytes()[..], &[255; 4], b"Tadb", b"abcd"].concat();
    // This one block is hidden without a start value, which is the same as one of zeros.
    rights = aes(&key, &[0; BLOCK], &rights, true).unwrap();
    let facts = format!(
        "<</Filter/Standard/V 5/R {revision}/Length 256/P {RIGHTS}/O{}/U{}/OE{}/UE{}/Perms{}\
         /StmF/StdCF/StrF/StdCF/CF<</StdCF<</CFM/AESV3/AuthEvent/DocOpen/Length 32>>>>>>",
        hex(&owner.0),
        hex(&user.0),
        hex(&owner.1),
        hex(&user.1),
        hex(&rights)
    );
    (facts, Crypt { key, cipher: Cipher::Aes256 })
}

fn input(bytes: &[u8]) -> Input {
    Input::new(samples::file(bytes)).unwrap()
}

/// Windows opens the same files, so both must understand the format in the same way.
#[test]
fn every_kind_of_protection_opens_with_both_passwords() {
    for revision in [2, 3, 4, 5, 6] {
        let file = protected(revision, "open", "master");
        assert_eq!(Pdf::open(input(&file), None).err(), Some("needs_password"), "{revision}");
        assert_eq!(Pdf::open(input(&file), Some("wrong")).err(), Some("wrong_password"), "{revision}");
        for password in ["open", "master"] {
            let pdf = Pdf::open(input(&file), Some(password)).unwrap_or_else(|code| panic!("{password}: {code}"));
            assert_eq!(pdf.letters(0)[0].text, "secret", "{revision} {password}");
        }
    }
}

#[test]
fn a_file_without_a_password_for_reading_just_opens() {
    for revision in [4, 6] {
        let pdf = Pdf::open(input(&protected(revision, "", "master")), None).ok().unwrap();
        assert_eq!(pdf.letters(0)[0].text, "secret");
    }
}

/// Made by another program from the description of the format.
#[test]
fn the_newest_check_of_a_password() {
    let hash = hash_256(b"open", b"checking", &[], 6).unwrap();
    assert_eq!(hex(&hash), "<A7822CABFB99623AFE58FF3CEB6159A70A53DB489CF81D41D6C1B088753E753E>");
}
