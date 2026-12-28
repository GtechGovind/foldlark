use super::*;

/// Amazon's own examples, from the documentation of signature version 4 for S3.
fn signer() -> Signer {
    Signer {
        key: "AKIAIOSFODNN7EXAMPLE".into(),
        secret: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".into(),
        region: "us-east-1".into(),
        host: "examplebucket.s3.amazonaws.com".into(),
    }
}

/// 24 May 2013.
const DAY: u64 = 1_369_353_600;

fn proof(request: &ToSign) -> String {
    let headers = signer().headers(request, DAY).unwrap();
    let (_, header) = headers.iter().find(|(name, _)| *name == "Authorization").unwrap();
    header.split_once("Signature=").unwrap().1.to_owned()
}

#[test]
fn known_signatures() {
    let range = [("range", "bytes=0-9".to_owned())];
    let get = ToSign { verb: "GET", path: "/test.txt", query: &[], headers: &range, body: b"" };
    assert_eq!(proof(&get), "f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41");
    let list = ToSign { verb: "GET", path: "/", query: &[("prefix", "J"), ("max-keys", "2")], headers: &[], body: b"" };
    assert_eq!(proof(&list), "34b48302e7b5fa45bde8084f4b7868a86f0a534bc59db6670ed5711ef69dc6f7");
    let life = ToSign { verb: "GET", path: "/", query: &[("lifecycle", "")], headers: &[], body: b"" };
    assert_eq!(proof(&life), "fea454ca298b7da1c68078a5d1bdbfbbe0d65c699e0f91ac7a200a0136783543");
}
