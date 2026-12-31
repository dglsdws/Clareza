use super::*;

#[test]
fn base64_comes_back_the_same() {
    for data in [&b""[..], b"f", b"fo", b"foo", b"foob", b"fooba", b"foobar"] {
        assert_eq!(base64_decode(&base64_encode(data)).unwrap(), data);
    }
    assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    assert_eq!(base64_encode(b"fo"), "Zm8=");
    assert!(base64_decode("a*b").is_none());
}

#[test]
fn dates_of_other_programs_are_understood() {
    let iso_from_unix = |s| iso_seconds(Timestamp::from_second(s).unwrap());
    assert_eq!(iso_from_unix(0), "1970-01-01T00:00:00Z");
    assert_eq!(iso_from_unix(1_798_761_600), "2027-01-01T00:00:00Z");
    assert_eq!(iso_from_unix(951_782_400), "2000-02-29T00:00:00Z");
    // No time zone means UTC; `+0200` equals `+02:00`; milliseconds are
    // kept.
    assert_eq!(
        normalize_date("2026-04-28T16:31:12"),
        "2026-04-28T16:31:12Z"
    );
    assert_eq!(
        normalize_date("2016-04-28T16:31:12.27+0200"),
        "2016-04-28T16:31:12.270+02:00"
    );
    assert_eq!(normalize_date("2026-04-28"), "2026-04-28T00:00:00Z");
    assert_eq!(normalize_date("ontem"), "");
    assert_eq!(normalize_date("2026-02-30T10:00:00Z"), "");
    assert_eq!(
        normalize_date(" 2026-04-28T16:31:12.000001-03:00 "),
        "2026-04-28T16:31:12.000001-03:00"
    );
    // The same instant, whatever the time zone it was written in.
    assert_eq!(
        parse_date("2026-04-28T16:31:12-03:00"),
        parse_date("2026-04-28T19:31:12Z")
    );
    // .NET writes seven decimal places.
    assert!(parse_date("2026-04-28T16:31:12.1234567-03:00").is_some());
}

#[test]
fn date_without_zone_before_the_issue_is_local() {
    let brasilia = Offset::constant(-3).to_time_zone();
    let fix = |text| local_if_before(text, "2026-12-21T22:51:11Z", &brasilia);
    assert_eq!(
        fix("2026-12-21T20:58:16").as_deref(),
        Some("2026-12-21T23:58:16Z")
    );
    // Already fits as UTC; has a time zone; or doesn't fit at all.
    assert_eq!(fix("2026-12-21T23:00:00"), None);
    assert_eq!(fix("2026-12-21T20:58:16Z"), None);
    assert_eq!(fix("2026-12-20T20:58:16"), None);
}

#[test]
fn guids_are_made_and_recognized() {
    let g = new_guid();
    assert_eq!(normalize_guid(&g).as_deref(), Some(g.as_str()));
    assert_eq!(&g[14..15], "4");
    assert_ne!(g, new_guid());
    assert_eq!(
        normalize_guid("{9E913DA8-860C-4D48-9D94-CCCCC2E1D9CA}").as_deref(),
        Some("9e913da8-860c-4d48-9d94-ccccc2e1d9ca")
    );
    assert!(normalize_guid("../../x").is_none());
    assert!(is_ifc_guid("1XbKhGD91DvhOpYZbhzGTI"));
    assert!(!is_ifc_guid("#123"));
}
