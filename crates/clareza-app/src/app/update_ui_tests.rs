use super::*;
use jiff::civil::date;

#[test]
fn only_a_later_version_is_news() {
    let of = |installed, latest: &str| {
        compare(installed, &format!(r#"{{"version":"{latest}","other":1}}"#))
    };
    let newer = |v: &str| Found::Newer(v.into());
    assert_eq!(of("1.9.0", "1.10.0"), newer("1.10.0"));
    assert_eq!(of("1.0.0-rc1", "1.0.0"), newer("1.0.0"));
    assert_eq!(of("1.0.0", "1.0.0"), Found::Current);
    assert_eq!(of("1.0.0", "1.0.0-rc2"), Found::Current);
    assert_eq!(of("2.0.0", "1.9.9"), Found::Current);
    assert_eq!(of("1.0.0-rc2", "1.0.0-rc10"), newer("1.0.0-rc10"));
    assert_eq!(of("1.0.0-beta3", "1.0.0-rc1"), newer("1.0.0-rc1"));
    for bad in [
        "",
        "1.0",
        "1.0.0.0",
        "1.x.0",
        "-1.0.0",
        "+9.0.0",
        "9.0.0-",
        "9.0.0-rc",
        "9.0.0-rc1 from elsewhere",
        "<b>9.0.0</b>",
    ] {
        assert_eq!(of("1.0.0", bad), Found::Failed, "{bad}");
    }
    assert_eq!(compare("1.0.0", "<html>"), Found::Failed);
}

/// A site that gives the same answer to one request, and returns it.
fn site_with(answer: String) -> (String, std::thread::JoinHandle<String>) {
    let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let site = format!("http://{}/", door.local_addr().unwrap());
    let served = std::thread::spawn(move || {
        let (mut to, _) = door.accept().unwrap();
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            to.read_exact(&mut byte).unwrap();
            request.push(byte[0]);
        }
        // The reader may leave before the end of a long answer.
        let _ = std::io::Write::write_all(&mut to, answer.as_bytes());
        String::from_utf8(request).unwrap()
    });
    (site, served)
}

#[test]
fn the_number_comes_from_the_site() {
    let page = |status: &str, body: &str| {
        let size = body.len();
        format!("HTTP/1.1 {status}\r\nContent-Length: {size}\r\n\r\n{body}")
    };
    let body = r#"{"version":"9.0.0"}"#;
    let (site, served) = site_with(page("200 OK", body));
    assert_eq!(read(&site).as_deref(), Some(body));
    let request = served.join().unwrap();
    assert!(request.starts_with("GET /version.json HTTP/1.1\r\n"));
    // What goes along: nothing about the person, the system or the version.
    let mut sent: Vec<_> = (request.lines().skip(1))
        .filter_map(|l| Some(l.split_once(':')?.0.to_lowercase()))
        .collect();
    sent.sort();
    assert_eq!(sent, ["accept", "host", "user-agent"]);
    assert!(request.contains(": Clareza\r\n"));

    for bad in [
        page("404 Not Found", body),
        page("200 OK", &" ".repeat(5000)),
        "not a site".to_owned(),
    ] {
        let (site, served) = site_with(bad);
        assert_eq!(read(&site), None);
        served.join().unwrap();
    }
}

/// Uses the internet: the certificates come from the system.
#[test]
#[ignore = "needs the internet"]
fn a_site_with_a_certificate_answers() {
    let mut text = String::new();
    let page = get("https://index.crates.io/config.json").unwrap();
    page.take(MAX_BYTES).read_to_string(&mut text).unwrap();
    assert!(text.contains("crates.io"), "{text}");
    assert!(get("https://expired.badssl.com/").is_none());
    assert!(get("https://self-signed.badssl.com/").is_none());
}

/// Uses the internet: the real site.
#[test]
#[ignore = "needs the internet"]
fn the_site_has_the_number_of_a_version() {
    let answer = read(help::SITE).unwrap();
    assert_ne!(compare(INSTALLED, &answer), Found::Failed, "{answer}");
}

#[test]
fn the_check_follows_the_settings() {
    let (today, before) = (date(2026, 12, 25), Some(date(2026, 12, 24)));
    assert!(is_due(CheckUpdates::OnOpen, Some(today), today));
    assert!(is_due(CheckUpdates::Daily, None, today));
    assert!(is_due(CheckUpdates::Daily, before, today));
    assert!(!is_due(CheckUpdates::Daily, Some(today), today));
    assert!(!is_due(CheckUpdates::Never, None, today));
}
