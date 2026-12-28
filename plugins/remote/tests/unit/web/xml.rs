use super::*;

#[test]
fn a_document_in_parts() {
    let text = "<?xml version='1.0'?><!DOCTYPE a [<!ENTITY x 'y'>]><!-- <b> --><D:a x=\"1\"><b/>1 &lt; 2 &#x41;&#66; &x; \
                &amp<![CDATA[<raw>&amp;]]></D:a>";
    let parts: Vec<_> = Xml::new(text).filter(|part| *part != Part::Text("]>".into())).collect();
    assert_eq!(
        parts,
        [
            Part::Start("a"),
            Part::Start("b"),
            Part::End("b"),
            Part::Text("1 < 2 AB &x; &amp".into()),
            Part::Text("<raw>&amp;".into()),
            Part::End("a"),
        ]
    );
}

#[test]
fn damaged_documents_only_end() {
    let text = "<a><b>text</b><c d='e'/><![CDATA[x]]></a>";
    for end in 0..text.len() {
        assert!(Xml::new(&text[..end]).count() <= 8);
    }
    assert_eq!(texts(text, "b"), ["text"]);
    assert_eq!(texts("<a>&#xFFFFFFFF;&#0;&;</a>", "a").len(), 1);
    assert_eq!(escape("<&>"), "&lt;&amp;&gt;");
}
