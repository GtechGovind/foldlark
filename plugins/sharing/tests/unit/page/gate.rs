use super::*;

#[test]
fn only_the_first_phone_gets_in() {
    let (phone, other) = (IpAddr::from([10, 0, 0, 1]), IpAddr::from([10, 0, 0, 2]));
    let gate = Gate::new().unwrap();
    assert_eq!((gate.secret().len(), gate.pass().len(), gate.code.len()), (22, 22, 4));
    assert_eq!(gate.who(gate.secret(), phone), Guest::First);
    // The pass is worth nothing before somebody has opened the page.
    for wrong in ["", "x", gate.pass(), &gate.secret()[..21]] {
        assert_eq!(gate.who(wrong, phone), Guest::Stranger);
    }
    assert!(gate.enter(phone) && !gate.enter(other) && !gate.enter(phone));
    assert_eq!(gate.who(gate.pass(), phone), Guest::Known);
    assert_eq!(gate.who(gate.pass(), other), Guest::Stranger);
    assert_eq!((gate.who(gate.secret(), phone), gate.who(gate.secret(), other)), (Guest::Late, Guest::Late));
}
