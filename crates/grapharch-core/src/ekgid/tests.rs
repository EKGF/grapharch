use {super::*, std::str::FromStr};

const VALID: &str = "urn:uuid:01942b6e-7c1a-7f3e-9b52-4d8e6a10c3f7";

#[test]
fn a_lower_case_uuid_urn_of_version_7_is_an_ekgid() {
    let ekgid = Ekgid::try_new(VALID).unwrap();
    assert_eq!(ekgid.to_string(), VALID);
    assert_eq!(ekgid.as_str(), VALID);
    assert_eq!(Ekgid::from_str(VALID).unwrap(), ekgid);
    assert_eq!(ekgid.unix_milliseconds(), 0x0194_2b6e_7c1a);
    for variant in ["8", "9", "a", "b"] {
        let other =
            format!("urn:uuid:01942b6e-7c1a-7f3e-{variant}b52-4d8e6a10c3f7");
        assert!(Ekgid::try_new(&other).is_ok(), "{other}");
    }
}

#[test]
fn every_other_identifier_is_refused_with_its_reason() {
    for (text, refusal, reason) in [
        (
            "urn:uuid:0b0e6c1e-5d3a-4f6b-9c1d-2e7a8b9c0d1e",
            EkgidRefusal::Version('4'),
            "it is a UUID of version 4, and an EKGID is of version 7",
        ),
        (
            "urn:uuid:2ed6657d-e927-568b-95e1-2665a8aea6a2",
            EkgidRefusal::Version('5'),
            "it is a UUID of version 5, and an EKGID is of version 7",
        ),
        (
            "urn:uuid:01942B6E-9B77-7E02-A4C3-6D8F1B3E5A79",
            EkgidRefusal::Capitals,
            "it has capitals, and an EKGID is in lower case",
        ),
        (
            "URN:UUID:01942b6e-9b77-7e02-a4c3-6d8f1b3e5a79",
            EkgidRefusal::Capitals,
            "it has capitals, and an EKGID is in lower case",
        ),
        (
            "https://ekgf.org/catalog/id/use-case/locations",
            EkgidRefusal::WebAddress,
            "it is a web address, and an EKGID is a UUID URN",
        ),
        (
            "http://example.org/01942b6e-7c1a-7f3e-9b52-4d8e6a10c3f7",
            EkgidRefusal::WebAddress,
            "it is a web address, and an EKGID is a UUID URN",
        ),
        (
            "urn:harbour:berths",
            EkgidRefusal::NotUuidUrn,
            "it does not start with urn:uuid:",
        ),
        (
            "01942b6e-7c1a-7f3e-9b52-4d8e6a10c3f7",
            EkgidRefusal::NotUuidUrn,
            "it does not start with urn:uuid:",
        ),
        (
            "urn:uuid:01942b6e7c1a7f3e9b524d8e6a10c3f7",
            EkgidRefusal::Malformed,
            "what follows urn:uuid: is not a UUID of 8, 4, 4, 4 and 12 \
             hexadecimal digits",
        ),
        (
            "urn:uuid:01942b6e-7c1a-7f3e-9b52-4d8e6a10c3f",
            EkgidRefusal::Malformed,
            "what follows urn:uuid: is not a UUID of 8, 4, 4, 4 and 12 \
             hexadecimal digits",
        ),
        (
            "urn:uuid:01942b6e-7c1a-7f3e-9b52-4d8e6a10c3g7",
            EkgidRefusal::Malformed,
            "what follows urn:uuid: is not a UUID of 8, 4, 4, 4 and 12 \
             hexadecimal digits",
        ),
        (
            "urn:uuid:01942b6e-7c1a-7f3e-cb52-4d8e6a10c3f7",
            EkgidRefusal::Variant('c'),
            "its fourth group starts with c, and that of an EKGID with 8, 9, \
             a or b",
        ),
    ] {
        let refused = Ekgid::try_new(text).unwrap_err();
        assert_eq!(refused, refusal, "{text}");
        assert_eq!(refused.to_string(), reason, "{text}");
    }
}

#[test]
fn a_new_ekgid_is_valid_and_starts_with_the_time_of_now() {
    let before = now();
    let ekgid = Ekgid::mint();
    let after = now();
    assert_eq!(Ekgid::try_new(ekgid.as_str()).unwrap(), ekgid);
    assert!((before..=after).contains(&ekgid.unix_milliseconds()));
}

#[test]
fn new_ekgids_differ_and_sort_in_the_order_they_were_made() {
    let made: Vec<Ekgid> = (0..1000).map(|_| Ekgid::mint()).collect();
    let mut sorted = made.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted, made);
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis()
        .try_into()
        .unwrap()
}
