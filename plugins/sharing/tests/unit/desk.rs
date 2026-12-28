use super::*;
use crate::test_place::TestPlace;

fn offered(name: &str, size: u64) -> Offered {
    Offered { name: name.into(), size }
}

const PHONE: (&str, Kind, &str) = ("Phone", Kind::Phone, "1234");

#[test]
fn nothing_is_saved_before_a_yes_and_the_end_is_told_once() {
    let (place, desk, told) = (TestPlace::new("desk"), Desk::default(), Mutex::new(Vec::new()));
    let tell = |event| told.lock().unwrap().push(event);
    let mut request =
        Incoming::ask(&desk, &tell, &place, PHONE, vec![offered(r"..\a.txt", 2), offered("b", 0)]).unwrap();
    assert_eq!(request.answer(), None);
    assert!(request.begin(0).is_err() && place.names().is_empty());
    desk.answer(99, true);
    assert_eq!(request.answer(), None);
    desk.answer(1, true);

    let mut file = request.begin(0).unwrap();
    file.write(b"hi").unwrap();
    request.moved(2);
    assert!(!request.keep(file).unwrap());
    assert!(request.keep(request.begin(1).unwrap()).unwrap());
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
    let request = Incoming::ask(&desk, &tell, &place, PHONE, vec![offered("a", 1)]).unwrap();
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
        assert_eq!(Incoming::ask(&desk, &tell, &place, PHONE, files).err(), Some(code));
    }
    assert_eq!(told.lock().unwrap().len(), 2);
}
