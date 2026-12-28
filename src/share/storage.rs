//! Storage of one's own that speaks the language of Amazon S3, as Cloudflare R2, Backblaze B2, MinIO and others do.
//! What's sent is signed with the key, and the key itself is never sent.

use super::web::{Answer, Ask, address, escape, kind_of};
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Storage {
    /// Where it's sent, without the bucket.
    pub address: String,
    pub bucket: String,
    /// `auto` if it's empty, which is what Cloudflare wants.
    pub region: String,
    pub key: String,
    pub secret: String,
    /// What the links start with, if that's another address.
    pub public: String,
    pub folder: String,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn sign(key: &[u8], words: &str) -> Vec<u8> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("any length will do");
    mac.update(words.as_bytes());
    mac.finalize().into_bytes().to_vec()
}

/// The day and the time in Greenwich, as `20261228T005500Z`.
fn stamp(unix: u64) -> String {
    let (day, time) = ((unix / 86_400) as i64, unix % 86_400);
    // Years that start in March have their odd day at the end.
    let days = day + 719_468;
    let era = days.div_euclid(146_097);
    let of_era = days.rem_euclid(146_097);
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let (d, m) = (of_year - (153 * month + 2) / 5 + 1, if month < 10 { month + 3 } else { month - 9 });
    let y = year + era * 400 + i64::from(m <= 2);
    format!("{y:04}{m:02}{d:02}T{:02}{:02}{:02}Z", time / 3600, time / 60 % 60, time % 60)
}

impl Storage {
    pub fn lacks(&self) -> Option<&'static str> {
        [(&self.address, "the address"), (&self.bucket, "the bucket"), (&self.key, "the key"), (&self.secret, "the secret key")].into_iter().find(|(value, _)| value.trim().is_empty()).map(|(_, words)| words)
    }

    /// The address on a bucket's own page ends in the bucket, which would then be there twice. It's only left off where the links
    /// wouldn't open otherwise: whoever has them lead to a folder of that name gets what they set up.
    pub fn tidy(&mut self) {
        let end = format!("/{}", escape(self.bucket.trim(), ""));
        let [address, public] = [&self.address, &self.public].map(|one| one.trim().trim_end_matches('/'));
        let good = public.is_empty() || (public.ends_with(&end) && public != address);
        if let Some(short) = address.strip_suffix(&end)
            && !short.ends_with('/')
            && !good
        {
            self.address = short.to_owned();
        }
    }

    /// Where a new file goes.
    pub fn place(&self, name: &str) -> String {
        let folder = self.folder.trim().trim_matches('/');
        if folder.is_empty() { name.to_owned() } else { format!("{folder}/{name}") }
    }

    fn at(&self, place: &str) -> String {
        format!("{}/{}/{}", self.address.trim().trim_end_matches('/'), escape(self.bucket.trim(), ""), escape(place, "/"))
    }

    pub fn link(&self, place: &str) -> String {
        let public = self.public.trim().trim_end_matches('/');
        if public.is_empty() { self.at(place) } else { format!("{public}/{}", escape(place, "/")) }
    }

    pub fn put(&self, place: &str, file: Vec<u8>, now: u64) -> Result<Ask, String> {
        self.signed("PUT", place, Some(kind_of(place.rsplit('.').next().unwrap_or_default())), file, now)
    }

    pub fn delete(&self, place: &str, now: u64) -> Result<Ask, String> {
        self.signed("DELETE", place, None, Vec::new(), now)
    }

    /// Signature version 4, the way Amazon describes it.
    fn signed(&self, method: &str, place: &str, kind: Option<&str>, body: Vec<u8>, now: u64) -> Result<Ask, String> {
        let url = self.at(place);
        let at = address(&url)?;
        let (time, sum) = (stamp(now), hex(&Sha256::digest(&body)));
        let host = if at.port == if at.safe { 443 } else { 80 } { at.host } else { format!("{}:{}", at.host, at.port) };
        let mut headers: Vec<(String, String)> = Vec::new();
        if let Some(kind) = kind {
            headers.push(("content-type".into(), kind.into()));
        }
        headers.extend([("host".into(), host), ("x-amz-content-sha256".into(), sum.clone()), ("x-amz-date".into(), time.clone())]);
        let names = headers.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(";");
        let lines: String = headers.iter().map(|(name, value)| format!("{name}:{value}\n")).collect();
        let asked = format!("{method}\n{}\n\n{lines}\n{names}\n{sum}", at.path);
        let region = if self.region.trim().is_empty() { "auto" } else { self.region.trim() };
        let scope = format!("{}/{region}/s3/aws4_request", &time[..8]);
        let words = format!("AWS4-HMAC-SHA256\n{time}\n{scope}\n{}", hex(&Sha256::digest(asked.as_bytes())));
        let key = [&time[..8], region, "s3", "aws4_request"].into_iter().fold(format!("AWS4{}", self.secret.trim()).into_bytes(), |key, part| sign(&key, part));
        let seal = hex(&sign(&key, &words));
        // The PC says for itself which host it's talking to.
        headers.retain(|(name, _)| name != "host");
        headers.push(("authorization".into(), format!("AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={names}, Signature={seal}", self.key.trim())));
        Ok(Ask { method: method.into(), url, headers, body })
    }
}

/// Why it said no.
pub fn why(answer: &Answer) -> String {
    let words = answer.words();
    let code = words.split_once("<Code>").and_then(|(_, rest)| rest.split_once("</Code>")).map_or("", |(code, _)| code);
    match code {
        "InvalidAccessKeyId" | "SignatureDoesNotMatch" | "Unauthorized" => "Your storage doesn’t know that key".into(),
        "NoSuchBucket" | "InvalidBucketName" => "There’s no bucket with that name".into(),
        "AccessDenied" => "That key isn’t allowed to do this".into(),
        "RequestTimeTooSkewed" => "The clock of this PC is wrong, so your storage said no".into(),
        "AuthorizationHeaderMalformed" | "InvalidRegionName" => "That isn’t the right region".into(),
        _ => match answer.status {
            401 | 403 => "Your storage didn’t accept that key".into(),
            300..=399 => "Your storage is at another address or in another region".into(),
            status => format!("Your storage didn’t take it ({status})"),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made_up() -> Storage {
        Storage { address: "https://made-up.r2.example.com/".into(), bucket: "shots".into(), key: "MADEUPKEY".into(), secret: "made/up+secret".into(), folder: "/my snaps/".into(), ..Default::default() }
    }

    #[test]
    fn the_time_is_told_as_amazon_wants_it() {
        assert_eq!([0, 951_782_400, 1_798_419_300, 4_102_444_799].map(stamp), ["19700101T000000Z", "20000229T000000Z", "20261228T005500Z", "20991231T235959Z"]);
    }

    /// The seals were made by Amazon's own library for the same requests (see docs/notes.md).
    #[test]
    fn it_is_signed_the_way_amazon_does_it() {
        let seal = |ask: &Ask| ask.headers.iter().find(|(name, _)| name == "authorization").unwrap().1.rsplit('=').next().unwrap().to_owned();
        let mut storage = made_up();
        let ask = storage.put(&storage.place("a1.png"), b"made up dots".to_vec(), 1_798_419_300).unwrap();
        assert_eq!(ask.url, "https://made-up.r2.example.com/shots/my%20snaps/a1.png");
        assert!(!ask.headers.iter().any(|(_, value)| value.contains("made/up+secret")));
        assert_eq!(seal(&ask), "78ffe0d514ed2fb536e0155a5e3737b5d4272f4c1612a5e50b20f5bb72327f64");
        (storage.address, storage.region) = ("http://localhost:9000".into(), "us-east-1".into());
        assert_eq!(seal(&storage.delete("a1.png", 1_798_419_300).unwrap()), "fe07b28f5f926c0d799500c4162596c27accaa857135fa71fc9609304a2adb16");
    }

    #[test]
    fn links_start_with_the_public_address_if_there_is_one() {
        let mut storage = made_up();
        assert_eq!(storage.link("a b.png"), "https://made-up.r2.example.com/shots/a%20b.png");
        storage.public = "https://pics.example.com/".into();
        assert_eq!(storage.link("x/a.png"), "https://pics.example.com/x/a.png");
        storage.bucket.clear();
        assert_eq!(storage.lacks(), Some("the bucket"));
    }

    #[test]
    fn the_address_of_the_bucket_itself_does_as_well() {
        let of = |address: &str, public: &str| {
            let mut storage = Storage { address: address.into(), public: public.into(), ..made_up() };
            storage.tidy();
            (storage.put("a.png", Vec::new(), 0).unwrap().url, storage.link("a.png"))
        };
        let (sent, link) = ("https://one.example/shots/a.png".to_owned(), "https://pics.example/a.png".to_owned());
        for address in ["https://one.example", "https://one.example/shots", " https://one.example/shots/ "] {
            assert_eq!(of(address, "https://pics.example"), (sent.clone(), link.clone()), "{address}");
        }
        assert_eq!(of("https://one.example/shots", "https://one.example/shots/"), (sent.clone(), sent.clone()));
        // These open as they are.
        let twice = "https://one.example/shots/shots/a.png".to_owned();
        assert_eq!(of("https://one.example/shots", ""), (twice.clone(), twice.clone()));
        assert_eq!(of("https://one.example/shots", "https://pics.example/shots"), (twice, "https://pics.example/shots/a.png".into()));
        // A name is not a bucket.
        assert_eq!(of("https://shots", "https://pics.example").0, "https://shots/shots/a.png");
    }

    #[test]
    fn a_no_is_said_in_plain_words() {
        let no = |status, code: &str| why(&Answer { status, body: format!("<?xml version=\"1.0\"?><Error><Code>{code}</Code><Message>x</Message></Error>").into_bytes(), ..Default::default() });
        assert!(no(404, "NoSuchBucket").contains("bucket") && no(403, "SignatureDoesNotMatch").contains("key") && no(500, "Odd").contains("500"));
    }
}
