use super::*;
use crate::test_place::TestPlace;

fn offered(name: &str, size: u64) -> Offered {
    Offered { name: name.into(), size, token: None }
}

fn phone() -> From<'static> {
    From { name: "Phone", kind: Kind::Phone, code: "1234", met: Met::Stranger }
}

#[test]
fn nothing_is_saved_before_a_yes_and_the_end_is_told_once() {
    let (place, desk, told) = (TestPlace::new("desk"), Desk::default(), Mutex::new(Vec::new()));
    let tell = |event| told.lock().unwrap().push(event);
    let mut request =
        Incoming::ask(&desk, &tell, &place, phone(), vec![offered(r"..\a.txt", 2), offered("b", 0)]).unwrap();
    assert_eq!(request.answer(), None);
    assert!(request.begin(0).is_err() && place.names().is_empty());
    desk.answer(99, true);
    assert_eq!(request.answer(), None);
    desk.answer(1, true);

    let mut file = request.begin(0).unwrap();
    file.write(b"hi").unwrap();
    request.moved(2);
    assert!(!request.keep(0, file).unwrap());
    let empty = request.begin(1).unwrap();
    assert!(request.keep(1, empty).unwrap());
    assert!(request.begin(2).is_err());
    drop(request);
    assert_eq!(place.names(), ["a.txt", "b"]);

    let told = told.into_inner().unwrap();
    let Nearby::Request(shown) = &told[0] else { panic!() };
    assert_eq!((&shown.names[..], shown.count, shown.bytes), (&["a.txt".to_owned(), "b".into()][..], 2, 2));
    let done = Step::Done { files: 2, first: Some(place.join("a.txt")) };
    assert_eq!(told[1..], [Nearby::Receiving { request: 1, step: done }]);
    assert!(desk.lock().is_empty());
}

#[test]
fn a_request_that_is_dropped_or_cannot_fit_says_so() {
    let (place, desk, told) = (TestPlace::new("desk"), Desk::default(), Mutex::new(Vec::new()));
    let tell = |event| told.lock().unwrap().push(event);
    let mut request = Incoming::ask(&desk, &tell, &place, phone(), vec![offered("a", 1)]).unwrap();
    desk.answer(1, true);
    let file = request.begin(0).unwrap();
    // A second answer stops it in the middle.
    desk.answer(1, false);
    assert!(request.is_stopped());
    drop((file, request));
    assert!(place.names().is_empty());
    let lost = Step::Failed("connection_lost".into());
    assert_eq!(told.lock().unwrap()[1..], [Nearby::Receiving { request: 1, step: lost }]);

    for (files, code) in [
        (vec![], "too_many"),
        (vec![offered("a", 0); 1001], "too_many"),
        (vec![offered("a", u64::MAX), offered("b", 1)], "disk_full"),
        (vec![offered("a", 1 << 60)], "disk_full"),
    ] {
        assert_eq!(Incoming::ask(&desk, &tell, &place, phone(), files).err(), Some(code));
    }
    assert_eq!(told.lock().unwrap().len(), 2);
}

#[test]
fn after_a_break_everything_goes_on_from_where_it_was() {
    let (place, data) = (TestPlace::new("desk"), TestPlace::new("data"));
    let (desk, told) = (Desk::new(Kept::new(&data)), Mutex::new(Vec::new()));
    let tell = |event| told.lock().unwrap().push(event);
    let files = || {
        let file = |name: &str, size, token| Offered { token: Some([token; 16]), ..offered(name, size) };
        vec![file("one", 3, 1), file("two", 4, 2), offered("folder.zip", 5), file("last", 1, 4)]
    };
    let mut request = Incoming::ask(&desk, &tell, &place, phone(), files()).unwrap();
    desk.answer(1, true);
    assert_eq!(request.go_on(), [0, 0, 0, 0]);
    for (number, bytes) in [(0, &b"one"[..]), (1, b"tw"), (2, b"zi")] {
        let mut file = request.begin(number).unwrap();
        file.write(bytes).unwrap();
        if number == 0 { _ = request.keep(0, file).unwrap() } else { request.rest(number, file) }
    }
    request.fail("connection_lost");
    drop(request);
    assert_eq!(place.names(), ["one", "two.part"], "a part without a token is of no use");
    let Some(Nearby::Receiving { step, .. }) = told.lock().unwrap().pop() else { panic!() };
    assert_eq!(step, Step::Failed("can_go_on".into()));

    // A "no" leaves them for another time.
    let request = Incoming::ask(&desk, &tell, &place, phone(), files()).unwrap();
    desk.answer(2, false);
    drop(request);
    let mut request = Incoming::ask(&desk, &tell, &place, phone(), files()).unwrap();
    desk.answer(3, true);
    assert_eq!(request.go_on(), [3, 2, 0, 0]);
    assert!(request.begin(0).is_err() && request.confirm(1).is_err() && !request.confirm(0).unwrap());
    assert!(request.confirm(0).is_err(), "only once");
    for (number, bytes) in [(1, &b"o!"[..]), (2, b"zip!!"), (3, b"x")] {
        let mut file = request.begin(number).unwrap();
        file.write(bytes).unwrap();
        assert_eq!(request.keep(number, file).unwrap(), number == 3);
    }
    drop(request);
    assert_eq!(place.names(), ["folder.zip", "last", "one", "two"]);
    assert_eq!(std::fs::read(place.join("two")).unwrap(), b"two!");
    // Sent once more on purpose, they come once more.
    let mut request = Incoming::ask(&desk, &tell, &place, phone(), files()).unwrap();
    desk.answer(4, true);
    assert_eq!(request.go_on(), [0, 0, 0, 0]);
}

#[test]
fn a_whole_file_is_never_taken_for_a_part() {
    let (place, data) = (TestPlace::new("desk"), TestPlace::new("data"));
    let (desk, tell) = (Desk::new(Kept::new(&data)), |_| {});
    let file = |name: &str, size, token| Offered { token: Some([token; 16]), ..offered(name, size) };
    // The same token twice counts once.
    let files = || vec![file("film.part", 1, 1), file("other", 9, 2), file("again", 9, 2)];
    let mut request = Incoming::ask(&desk, &tell, &place, phone(), files()).unwrap();
    assert_eq!(request.files()[2].token, None);
    desk.answer(1, true);
    request.go_on();
    let mut whole = request.begin(0).unwrap();
    whole.write(b"1").unwrap();
    request.keep(0, whole).unwrap();
    request.fail("connection_lost");
    drop(request);
    let mut request = Incoming::ask(&desk, &tell, &place, phone(), files()).unwrap();
    desk.answer(2, true);
    assert_eq!(request.go_on(), [1, 0, 0]);
    request.fail("cancelled");
    assert_eq!(place.names(), ["film.part"]);
}

#[test]
fn what_is_cancelled_does_not_stay() {
    let (place, data) = (TestPlace::new("desk"), TestPlace::new("data"));
    let (desk, tell) = (Desk::new(Kept::new(&data)), |_| {});
    let files = vec![Offered { token: Some([7; 16]), ..offered("film", 9) }];
    let mut request = Incoming::ask(&desk, &tell, &place, phone(), files).unwrap();
    desk.answer(1, true);
    request.go_on();
    let mut file = request.begin(0).unwrap();
    file.write(b"film").unwrap();
    request.rest(0, file);
    request.fail("cancelled");
    assert!(place.names().is_empty());
}
