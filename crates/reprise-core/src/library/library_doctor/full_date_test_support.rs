use std::path::Path;

use super::remote::{RemoteProviderError, RemoteResolution, RemoteResolver};
use super::*;
use crate::fingerprint::FingerprintBackend;
use lofty::file::TaggedFileExt;
use lofty::prelude::*;

pub(super) fn raw_date_flac(dir: &Path, name: &str, date: &str) -> std::path::PathBuf {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sine.flac");
    let path = dir.join(name);
    std::fs::copy(source, &path).unwrap();
    let mut tagged = lofty::read_from_path(&path).unwrap();
    let tag = tagged.primary_tag_mut().unwrap();
    tag.set_title("Track".into());
    tag.set_artist("Artist".into());
    tag.set_album("Album".into());
    tag.insert_text(lofty::tag::ItemKey::RecordingDate, date.to_owned());
    tagged
        .primary_tag()
        .unwrap()
        .save_to_path(&path, lofty::config::WriteOptions::default())
        .unwrap();
    path
}

pub(super) struct YearResolver {
    pub(super) current: DoctorValue,
    pub(super) proposed: DoctorValue,
    pub(super) calls: usize,
}

impl RemoteResolver for YearResolver {
    fn resolve_track(
        &mut self,
        _: &RemoteTrackMetadata,
        _: &Path,
        _: Option<&dyn FingerprintBackend>,
        _: Option<&remote::AlbumMatch>,
        _: &mut dyn FnMut() -> ScanControl,
    ) -> Result<RemoteResolution, RemoteProviderError> {
        self.calls += 1;
        Ok(RemoteResolution {
            proposals: vec![DoctorProposal {
                track_id: 0,
                field: DoctorField::Year,
                current: self.current.clone(),
                proposed: self.proposed.clone(),
                source: ProposalSource::MusicBrainz,
                confidence: 95,
                preselected: false,
                reverted: false,
                never_preselect: false,
                problem_class: ProblemClass::MissingWrongYear,
                resolved_release_mbid: None,
                evidence: Vec::new(),
                local_fallback: None,
            }],
            groups: Vec::new(),
        })
    }
}

pub(super) fn raw_recording_date(path: &Path) -> Option<String> {
    lofty::read_from_path(path)
        .ok()?
        .primary_tag()
        .and_then(|tag| tag.get_string(lofty::tag::ItemKey::RecordingDate))
        .map(str::to_owned)
}

pub(super) fn file_contains_date_text(path: &Path, text: &str) -> bool {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(_) => return false,
    };
    [b"DATE=".as_slice(), b"YEAR=".as_slice()]
        .into_iter()
        .any(|key| {
            let mut value = key.to_vec();
            value.extend_from_slice(text.as_bytes());
            bytes.windows(value.len()).any(|window| window == value)
        })
}

pub(super) fn set_raw_date(path: &Path, date: &str) {
    let mut tagged = lofty::read_from_path(path).unwrap();
    let tag = tagged.primary_tag_mut().unwrap();
    tag.remove_date();
    tag.insert_text(lofty::tag::ItemKey::RecordingDate, date.to_owned());
    tag.save_to_path(path, lofty::config::WriteOptions::default())
        .unwrap();
}

pub(super) fn raw_audio_bytes(extension: &str) -> Vec<u8> {
    match extension {
        "flac" => {
            std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sine.flac"))
                .unwrap()
        }
        "mp3" => {
            let mut bytes = vec![0xFF, 0xFB, 0x90, 0x00];
            bytes.resize(417, 0);
            bytes.repeat(40)
        }
        "ogg" => min_vorbis(),
        "opus" => min_opus(),
        "m4a" => min_m4a(),
        "aac" => [
            0xFF, 0xF1, 0x4C, 0x40, 0x01, 0x7F, 0xFC, 0x00, 0x00, 0x20, 0x07,
        ]
        .repeat(10),
        "wav" => min_wav(),
        _ => panic!("unsupported audio fixture extension"),
    }
}

pub(super) fn raw_date_audio(dir: &Path, extension: &str, date: &str) -> std::path::PathBuf {
    let path = dir.join(format!("full-date.{extension}"));
    let bytes = if extension == "ogg" && date.is_empty() {
        min_vorbis_with_comments(&[
            "TITLE=Track",
            "ARTIST=Artist",
            "ALBUM=Album",
            "ALBUMARTIST=Artist",
            "DATE=",
        ])
    } else {
        raw_audio_bytes(extension)
    };
    std::fs::write(&path, bytes).unwrap();
    if extension == "ogg" && date.is_empty() {
        return path;
    }
    let mut tagged = lofty::read_from_path(&path).unwrap();
    if tagged.primary_tag().is_none() {
        tagged.insert_tag(lofty::tag::Tag::new(tagged.primary_tag_type()));
    }
    let tag = tagged.primary_tag_mut().unwrap();
    tag.set_title("Track".into());
    tag.set_artist("Artist".into());
    tag.set_album("Album".into());
    tag.insert_text(lofty::tag::ItemKey::AlbumArtist, "Artist".into());
    tag.insert_text(lofty::tag::ItemKey::RecordingDate, date.to_owned());
    tag.save_to_path(&path, lofty::config::WriteOptions::default())
        .unwrap();
    path
}

fn mp4_box(name: &[u8], body: Vec<u8>) -> Vec<u8> {
    let mut bytes = ((body.len() + 8) as u32).to_be_bytes().to_vec();
    bytes.extend_from_slice(name);
    bytes.extend(body);
    bytes
}

fn min_m4a() -> Vec<u8> {
    let ftyp = mp4_box(b"ftyp", b"M4A \0\0\0\0M4A isom".to_vec());
    let mut mdhd = vec![0; 12];
    mdhd.extend(8000u32.to_be_bytes());
    mdhd.extend(8000u32.to_be_bytes());
    mdhd.extend([0x55, 0xc4, 0, 0]);
    let mut hdlr = vec![0; 8];
    hdlr.extend(b"soun");
    hdlr.extend([0; 13]);
    let mut mp4a = vec![0; 6];
    mp4a.extend(1u16.to_be_bytes());
    mp4a.extend([0; 8]);
    mp4a.extend(1u16.to_be_bytes());
    mp4a.extend(16u16.to_be_bytes());
    mp4a.extend([0; 4]);
    mp4a.extend((8000u32 << 16).to_be_bytes());
    let mut stsd = vec![0; 4];
    stsd.extend(1u32.to_be_bytes());
    stsd.extend(mp4_box(b"mp4a", mp4a));
    let stbl = mp4_box(b"stbl", mp4_box(b"stsd", stsd));
    let minf = mp4_box(b"minf", stbl);
    let mut mdia = mp4_box(b"mdhd", mdhd);
    mdia.extend(mp4_box(b"hdlr", hdlr));
    mdia.extend(minf);
    let trak = mp4_box(b"trak", mp4_box(b"mdia", mdia));
    let mut moov = mp4_box(b"mvhd", vec![0; 100]);
    moov.extend(trak);
    [ftyp, mp4_box(b"moov", moov), mp4_box(b"mdat", vec![0; 16])].concat()
}

fn ogg_crc(data: &[u8]) -> u32 {
    let mut crc = 0u32;
    for &byte in data {
        crc ^= u32::from(byte) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 != 0 {
                (crc << 1) ^ 0x04c1_1db7
            } else {
                crc << 1
            };
        }
    }
    crc
}

fn ogg_page(flags: u8, granule: u64, sequence: u32, packet: &[u8]) -> Vec<u8> {
    let mut page = b"OggS".to_vec();
    page.extend([0, flags]);
    page.extend(granule.to_le_bytes());
    page.extend(1u32.to_le_bytes());
    page.extend(sequence.to_le_bytes());
    page.extend([0; 4]);
    page.push(1);
    page.push(packet.len() as u8);
    page.extend_from_slice(packet);
    let crc = ogg_crc(&page);
    page[22..26].copy_from_slice(&crc.to_le_bytes());
    page
}

fn min_vorbis() -> Vec<u8> {
    min_vorbis_with_comments(&[])
}

fn min_vorbis_with_comments(values: &[&str]) -> Vec<u8> {
    let mut identification = b"\x01vorbis".to_vec();
    identification.extend(0u32.to_le_bytes());
    identification.push(1);
    identification.extend(8000u32.to_le_bytes());
    identification.extend([0; 12]);
    identification.extend([0xB8, 1]);
    let mut comments = b"\x03vorbis".to_vec();
    comments.extend(1u32.to_le_bytes());
    comments.push(b'r');
    comments.extend((values.len() as u32).to_le_bytes());
    for value in values {
        comments.extend((value.len() as u32).to_le_bytes());
        comments.extend(value.as_bytes());
    }
    comments.push(1);
    let setup = b"\x05vorbis\0\0\0\x01";
    [
        ogg_page(2, 0, 0, &identification),
        ogg_page(0, 0, 1, &comments),
        ogg_page(0, 0, 2, setup),
        ogg_page(4, 8000, 3, &[0, 0]),
    ]
    .concat()
}

fn min_opus() -> Vec<u8> {
    let mut head = b"OpusHead".to_vec();
    head.extend([1, 1, 0, 0]);
    head.extend(48000u32.to_le_bytes());
    head.extend([0; 3]);
    let mut comments = b"OpusTags".to_vec();
    comments.extend(1u32.to_le_bytes());
    comments.push(b'r');
    comments.extend(0u32.to_le_bytes());
    [
        ogg_page(2, 0, 0, &head),
        ogg_page(0, 0, 1, &comments),
        ogg_page(4, 960, 2, &[0xf8, 0xff, 0xfe]),
    ]
    .concat()
}

fn min_wav() -> Vec<u8> {
    let data = vec![0; 1600];
    let mut body = b"WAVEfmt ".to_vec();
    body.extend(16u32.to_le_bytes());
    body.extend(1u16.to_le_bytes());
    body.extend(1u16.to_le_bytes());
    body.extend(8000u32.to_le_bytes());
    body.extend(16000u32.to_le_bytes());
    body.extend(2u16.to_le_bytes());
    body.extend(16u16.to_le_bytes());
    body.extend(b"data");
    body.extend((data.len() as u32).to_le_bytes());
    body.extend(data);
    let mut wav = b"RIFF".to_vec();
    wav.extend((body.len() as u32).to_le_bytes());
    wav.extend(body);
    wav
}
