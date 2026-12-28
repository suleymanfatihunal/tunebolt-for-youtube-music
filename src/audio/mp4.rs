//! Parçalı MP4 okuyucu (DASH). Yalnızca YouTube akışlarının kullandığı kutuları tanır:
//! başlıkta kod çözücü ayarı ve parça dizini, parçalarda örneklerin yeri ve süresi.
//! Dizin sayesinde istenen saniyeye, aradaki veriyi indirmeden atlanır.

use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Codec {
    /// AudioSpecificConfig
    Aac(Vec<u8>),
    /// Annex B başlangıç kodlarıyla hazırlanmış SPS ve PPS; NAL uzunluk alanının boyu.
    Avc { parameters: Vec<u8>, length_size: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    pub offset: u64,
    pub size: u32,
    /// `timescale` birimiyle
    pub start: u64,
    pub duration: u32,
}

#[derive(Debug, Clone)]
pub struct Init {
    pub codec: Codec,
    pub timescale: u32,
    pub segments: Vec<Segment>,
    default_duration: u32,
    default_size: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sample {
    pub decode_time: u64,
    /// Gösterim zamanının çözme zamanından farkı (yalnızca videoda).
    pub offset: i32,
    pub duration: u32,
    pub data: Range<usize>,
}

impl Init {
    pub fn duration(&self) -> f64 {
        self.segments.last().map_or(0.0, |last| self.seconds(last.start + u64::from(last.duration)))
    }

    pub fn seconds(&self, time: u64) -> f64 {
        time as f64 / f64::from(self.timescale.max(1))
    }

    /// Verilen saniyeyi içeren parça.
    pub fn segment_at(&self, seconds: f64) -> usize {
        let time = (seconds.max(0.0) * f64::from(self.timescale)) as u64;
        self.segments.partition_point(|segment| segment.start <= time).saturating_sub(1)
    }
}

struct Boxes<'a> {
    data: &'a [u8],
    position: usize,
}

/// Kutunun türü, içeriği ve başladığı yer.
type Found<'a> = ([u8; 4], &'a [u8], Range<usize>);

impl<'a> Iterator for Boxes<'a> {
    type Item = Found<'a>;

    fn next(&mut self) -> Option<Found<'a>> {
        let start = self.position;
        let kind = self.data.get(start + 4..start + 8)?.try_into().ok()?;
        let (size, header) = match be32(self.data, start)? as usize {
            0 => (self.data.len() - start, 8),
            1 => (usize::try_from(be64(self.data, start + 8)?).ok()?, 16),
            size => (size, 8),
        };
        let end = start.checked_add(size)?;
        let body = self.data.get(start + header..end)?;
        self.position = end;
        Some((kind, body, start..end))
    }
}

fn boxes(data: &[u8]) -> Boxes<'_> {
    Boxes { data, position: 0 }
}

fn child<'a>(data: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
    path.iter().try_fold(data, |data, kind| boxes(data).find(|(found, ..)| found == *kind).map(|(_, body, _)| body))
}

fn be16(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?))
}
fn be32(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?))
}
fn be64(data: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(data.get(at..at + 8)?.try_into().ok()?))
}

/// Dosyanın başını okur; `data` dizin kutusunun (sidx) sonuna kadar gelmelidir.
pub fn parse_init(data: &[u8]) -> Option<Init> {
    let moov = child(data, &[b"moov"])?;
    let media = child(moov, &[b"trak", b"mdia"])?;
    let header = child(media, &[b"mdhd"])?;
    let timescale = be32(header, if header.first()? == &1 { 20 } else { 12 })?;
    let descriptions = child(media, &[b"minf", b"stbl", b"stsd"])?;
    let codec = boxes(descriptions.get(8..)?).find_map(|(kind, body, _)| match &kind {
        b"mp4a" => audio_config(child(body.get(28..)?, &[b"esds"])?.get(4..)?).map(Codec::Aac),
        b"avc1" | b"avc3" => video_config(child(body.get(78..)?, &[b"avcC"])?),
        _ => None,
    })?;
    let defaults = child(moov, &[b"mvex", b"trex"]);
    let default = |at| defaults.and_then(|body| be32(body, at)).unwrap_or(0);
    let (_, index, place) = boxes(data).find(|(kind, ..)| kind == b"sidx")?;
    let segments = parse_index(index, place.end as u64, timescale)?;
    Some(Init { codec, timescale, segments, default_duration: default(12), default_size: default(16) })
}

/// Dizin kutusunun zaman birimi parçalarınkinden farklı olabilir; hepsi parçanın birimine çevrilir.
fn parse_index(body: &[u8], end: u64, timescale: u32) -> Option<Vec<Segment>> {
    let long = *body.first()? != 0;
    let index_scale = u64::from(be32(body, 8)?).max(1);
    let (mut time, first, mut at) = if long {
        (be64(body, 12)?, be64(body, 20)?, 28)
    } else {
        (u64::from(be32(body, 12)?), u64::from(be32(body, 16)?), 20)
    };
    let mut offset = end + first;
    let count = be16(body, at + 2)?;
    at += 4;
    let convert = |time: u64| time * u64::from(timescale) / index_scale;
    let mut segments = Vec::with_capacity(count.into());
    for _ in 0..count {
        let size = be32(body, at)? & 0x7fff_ffff;
        let next = time + u64::from(be32(body, at + 4)?);
        let duration = u32::try_from(convert(next) - convert(time)).ok()?;
        segments.push(Segment { offset, size, start: convert(time), duration });
        offset += u64::from(size);
        time = next;
        at += 12;
    }
    Some(segments)
}

/// esds içindeki tanımlayıcılar iç içedir: ES (3) > DecoderConfig (4) > DecoderSpecificInfo (5).
fn audio_config(mut data: &[u8]) -> Option<Vec<u8>> {
    loop {
        let tag = *data.first()?;
        let mut size = 0usize;
        let mut at = 1;
        loop {
            let byte = *data.get(at)?;
            at += 1;
            size = size << 7 | usize::from(byte & 0x7f);
            if byte & 0x80 == 0 {
                break;
            }
        }
        let body = data.get(at..)?;
        data = match tag {
            3 => body.get(3..)?,
            4 => body.get(13..)?,
            5 => return body.get(..size).map(<[u8]>::to_vec),
            _ => body.get(size..)?,
        };
    }
}

fn video_config(data: &[u8]) -> Option<Codec> {
    let length_size = usize::from(data.get(4)? & 3) + 1;
    let mut parameters = Vec::new();
    let mut at = 5;
    // Önce SPS'ler (sayısı 5 bit), sonra PPS'ler (8 bit).
    for mask in [0x1f, 0xff] {
        let count = data.get(at)? & mask;
        at += 1;
        for _ in 0..count {
            let size = usize::from(be16(data, at)?);
            at += 2;
            parameters.extend_from_slice(&[0, 0, 0, 1]);
            parameters.extend_from_slice(data.get(at..at + size)?);
            at += size;
        }
    }
    Some(Codec::Avc { parameters, length_size })
}

/// Bir parçadaki örnekler. `data` moof kutusuyla başlar; örneklerin yeri `data` içindedir.
pub fn parse_segment(init: &Init, data: &[u8]) -> Option<Vec<Sample>> {
    let mut samples = Vec::new();
    for (_, moof, place) in boxes(data).filter(|(kind, ..)| kind == b"moof") {
        let traf = child(moof, &[b"traf"])?;
        let header = child(traf, &[b"tfhd"])?;
        let flags = be32(header, 0)?;
        let mut at = 8;
        let mut optional = |flag: u32, size: usize| {
            let position = at;
            let present = flags & flag != 0;
            at += if present { size } else { 0 };
            present.then_some(position)
        };
        let _base = optional(0x1, 8);
        let _description = optional(0x2, 4);
        let duration = optional(0x8, 4).and_then(|at| be32(header, at)).unwrap_or(init.default_duration);
        let size = optional(0x10, 4).and_then(|at| be32(header, at)).unwrap_or(init.default_size);
        let start = child(traf, &[b"tfdt"])?;
        let mut time = if start.first()? == &1 { be64(start, 4)? } else { u64::from(be32(start, 4)?) };
        let mut cursor = 0;
        for (_, run, _) in boxes(traf).filter(|(kind, ..)| kind == b"trun") {
            let flags = be32(run, 0)?;
            let count = be32(run, 4)?;
            let mut at = 8;
            if flags & 0x1 != 0 {
                cursor = place.start.checked_add_signed(be32(run, at)? as i32 as isize)?;
                at += 4;
            }
            if flags & 0x4 != 0 {
                at += 4;
            }
            for _ in 0..count {
                let mut field = |flag: u32| {
                    let value = if flags & flag != 0 { be32(run, at) } else { None };
                    at += if value.is_some() { 4 } else { 0 };
                    value
                };
                let duration = field(0x100).unwrap_or(duration);
                let size = field(0x200).unwrap_or(size) as usize;
                field(0x400);
                let offset = field(0x800).unwrap_or(0) as i32;
                let end = cursor.checked_add(size).filter(|end| *end <= data.len())?;
                samples.push(Sample { decode_time: time, offset, duration, data: cursor..end });
                cursor = end;
                time += u64::from(duration);
            }
        }
    }
    (!samples.is_empty()).then_some(samples)
}
