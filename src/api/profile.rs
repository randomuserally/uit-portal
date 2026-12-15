use std::collections::{HashMap, HashSet};

use anyhow::{Context, Result, bail};
use bytes::{Buf, BytesMut};
use futures_util::StreamExt;
use reqwest::Client;
use serde_json::Value;
use tokio::sync::mpsc;

const PROFILE_URL: &str = "https://portal.uit.edu.vn/sinh-vien/ho-so";
const MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProfileScanItem {
    pub doc_type: String,
    pub label: String,
    pub status_label: Option<String>,
    pub status: Option<String>,
    pub locked: bool,
    pub locked_reason: Option<String>,
    pub image_base64: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct StudentProfile {
    // Root component props: `profile.studentId`, `studentCode`, `fullName`, `avatarUrl`.
    pub student_id: Option<u64>,
    pub student_code: Option<String>,
    pub full_name: Option<String>,
    pub avatar_base64: Option<String>,
    // `profile.personal.*`: identity, contact, and address fields from the personal tab.
    pub gender: Option<String>,
    pub date_of_birth: Option<String>,
    pub place_of_birth: Option<String>,
    pub ethnicity: Option<String>,
    pub religion: Option<String>,
    pub nationality: Option<String>,
    pub marital_status: Option<String>,
    pub school_email: Option<String>,
    pub personal_email: Option<String>,
    pub phone: Option<String>,
    pub id_card_number: Option<String>,
    pub id_card_issue_date: Option<String>,
    pub id_card_issue_place: Option<String>,
    pub passport_number: Option<String>,
    pub passport_date: Option<String>,
    pub passport_place: Option<String>,
    pub permanent_address: Option<String>,
    pub current_address: Option<String>,
    // `profile.<section>` component props hold the matching family, academic, and status tabs.
    pub personal: Option<Value>,
    pub membership: Option<Value>,
    pub bank: Option<Value>,
    pub background: Option<Value>,
    pub family: Option<Value>,
    pub academic: Option<Value>,
    pub health: Option<Value>,
    pub hobby: Option<Value>,
    pub rewards: Option<Value>,
    pub image_profile: Vec<ProfileScanItem>,
}

#[derive(Default)]
pub struct FlightParser {
    buffer: BytesMut,
    chunks: HashMap<String, Value>,
    current_profile: StudentProfile,
}

impl FlightParser {
    pub fn push(&mut self, bytes: &[u8]) -> Result<Vec<(String, Value)>> {
        self.consume(bytes, |_| {})
    }

    fn push_with_snapshots(&mut self, bytes: &[u8]) -> Result<Vec<StudentProfile>> {
        let mut snapshots = Vec::new();
        let mut last_snapshot: Option<StudentProfile> = None;
        self.consume(bytes, |parser| {
            if let Some(snapshot) = parser.profile_snapshot()
                && last_snapshot.as_ref() != Some(&snapshot)
            {
                last_snapshot = Some(snapshot.clone());
                snapshots.push(snapshot);
            }
        })?;
        Ok(snapshots)
    }

    fn consume(
        &mut self,
        bytes: &[u8],
        mut after_chunk: impl FnMut(&Self),
    ) -> Result<Vec<(String, Value)>> {
        self.buffer.extend_from_slice(bytes);
        let mut completed = Vec::new();

        loop {
            while self
                .buffer
                .first()
                .is_some_and(|byte| *byte == b'\n' || *byte == b'\r')
            {
                self.buffer.advance(1);
            }
            if self.buffer.is_empty() {
                break;
            }

            let Some(colon) = self.buffer.iter().position(|byte| *byte == b':') else {
                if self.buffer.len() > 16 {
                    bail!("RSC stream contains an invalid chunk identifier");
                }
                break;
            };
            let id_bytes = &self.buffer[..colon];
            if id_bytes.is_empty()
                || id_bytes.len() > 16
                || !id_bytes.iter().all(u8::is_ascii_hexdigit)
            {
                bail!("RSC stream contains an invalid chunk identifier");
            }
            let id = std::str::from_utf8(id_bytes)
                .context("RSC chunk identifier is not valid ASCII")?
                .to_owned();
            let body_start = colon + 1;

            if self.buffer.get(body_start) == Some(&b'T') {
                let Some(comma_offset) = self.buffer[body_start + 1..]
                    .iter()
                    .position(|byte| *byte == b',')
                else {
                    if self.buffer.len() > 32 {
                        bail!("RSC text chunk has an invalid length header");
                    }
                    break;
                };
                let comma = body_start + 1 + comma_offset;
                let length_bytes = &self.buffer[body_start + 1..comma];
                if length_bytes.is_empty() || !length_bytes.iter().all(u8::is_ascii_hexdigit) {
                    bail!("RSC text chunk has an invalid hexadecimal length");
                }
                let length_text = std::str::from_utf8(length_bytes)
                    .context("RSC text chunk length is not valid ASCII")?;
                let length = usize::from_str_radix(length_text, 16)
                    .context("RSC text chunk length is out of range")?;
                if length > MAX_FRAME_BYTES {
                    bail!("RSC text chunk exceeds the maximum supported size");
                }
                let payload_start = comma + 1;
                let frame_end = payload_start
                    .checked_add(length)
                    .context("RSC text chunk length overflowed")?;
                if self.buffer.len() < frame_end {
                    break;
                }

                let value = parse_text_payload(&self.buffer[payload_start..frame_end]);
                self.buffer.advance(frame_end);
                self.chunks.insert(id.clone(), value.clone());
                self.apply_chunk(&value);
                completed.push((id, value));
                after_chunk(self);
                continue;
            }

            let Some(line_end) = self.buffer[body_start..]
                .iter()
                .position(|byte| *byte == b'\n')
            else {
                if self.buffer.len() > MAX_FRAME_BYTES {
                    bail!("RSC line chunk exceeds the maximum supported size");
                }
                break;
            };
            let end = body_start + line_end;
            let payload_end = if end > body_start && self.buffer[end - 1] == b'\r' {
                end - 1
            } else {
                end
            };
            let payload = &self.buffer[body_start..payload_end];
            let value = parse_line_payload(payload)?;
            self.buffer.advance(end + 1);
            self.chunks.insert(id.clone(), value.clone());
            self.apply_chunk(&value);
            completed.push((id, value));
            after_chunk(self);
        }

        Ok(completed)
    }

    pub fn finish(&self) -> Result<()> {
        if self
            .buffer
            .iter()
            .all(|byte| *byte == b'\r' || *byte == b'\n')
        {
            Ok(())
        } else {
            bail!("RSC stream ended with an incomplete chunk")
        }
    }

    fn apply_chunk(&mut self, value: &Value) {
        if let Some(raw) = find_profile(value, &self.chunks, &mut HashSet::new(), 0) {
            let extracted = extract_profile(raw, &self.chunks);
            merge_profile(&mut self.current_profile, extracted);
            return;
        }

        if let Some(text) = value.as_str()
            && text.starts_with("data:image/")
            && self.current_profile.avatar_base64.is_none()
        {
            self.current_profile.avatar_base64 = extract_base64(text);
        } else if let Some(object) = value.as_object() {
            if object.contains_key("full_name")
                && object.contains_key("id_card_number")
                && object.contains_key("date_of_birth")
            {
                if let Some(resolved) = resolve_value(value, &self.chunks, &mut HashSet::new(), 0) {
                    apply_personal_fields(&mut self.current_profile, &resolved);
                    self.current_profile.personal = Some(resolved);
                }
            } else if object.contains_key("member_status")
                && object.contains_key("party_member_status")
            {
                self.current_profile.membership =
                    resolve_value(value, &self.chunks, &mut HashSet::new(), 0);
            } else if object.contains_key("bank_name") && object.contains_key("account_number") {
                self.current_profile.bank =
                    resolve_value(value, &self.chunks, &mut HashSet::new(), 0);
            } else if object.contains_key("priority_household_type")
                && object.contains_key("background")
            {
                self.current_profile.background =
                    resolve_value(value, &self.chunks, &mut HashSet::new(), 0);
            } else if object.contains_key("father")
                && object.contains_key("mother")
                && object.contains_key("siblings_information")
            {
                self.current_profile.family =
                    resolve_value(value, &self.chunks, &mut HashSet::new(), 0);
            } else if object.contains_key("student_code")
                && object.contains_key("faculty_name")
                && object.contains_key("major_name")
            {
                if self.current_profile.student_code.is_none() {
                    self.current_profile.student_code = object
                        .get("student_code")
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                }
                self.current_profile.academic =
                    resolve_value(value, &self.chunks, &mut HashSet::new(), 0);
            } else if object.contains_key("height_cm")
                && object.contains_key("weight_kg")
                && object.contains_key("general_health_status")
            {
                self.current_profile.health =
                    resolve_value(value, &self.chunks, &mut HashSet::new(), 0);
            } else if object.contains_key("sport_ids") && object.contains_key("likes_music") {
                self.current_profile.hobby =
                    resolve_value(value, &self.chunks, &mut HashSet::new(), 0);
            } else if object.contains_key("type")
                && object.contains_key("label")
                && object.contains_key("review")
            {
                if let Some(item) = extract_scan_item(value, &self.chunks) {
                    upsert_scan_item(&mut self.current_profile.image_profile, item);
                }
            }
        }

        // If the root profile arrived earlier with unresolved lazy references (e.g. `$1a`, `$19`),
        // refresh from the root profile whenever a new chunk arrives.
        let mut visited = HashSet::new();
        if let Some(raw) = self
            .chunks
            .values()
            .find_map(|chunk| find_profile(chunk, &self.chunks, &mut visited, 0))
        {
            let extracted = extract_profile(raw, &self.chunks);
            merge_profile(&mut self.current_profile, extracted);
        }
    }

    fn profile_snapshot(&self) -> Option<StudentProfile> {
        profile_has_content(&self.current_profile).then(|| self.current_profile.clone())
    }
}

fn parse_line_payload(payload: &[u8]) -> Result<Value> {
    if let Ok(value) = serde_json::from_slice(payload) {
        return Ok(value);
    }

    let text = std::str::from_utf8(payload).context("RSC line chunk is not valid UTF-8")?;
    let trimmed = text.trim_start();
    if matches!(trimmed.chars().next(), Some('{' | '[' | '"'))
        || trimmed == "null"
        || trimmed == "true"
        || trimmed == "false"
        || trimmed.starts_with('-')
        || trimmed.as_bytes().first().is_some_and(u8::is_ascii_digit)
    {
        bail!("RSC line chunk contains malformed JSON");
    }
    Ok(Value::String(text.to_owned()))
}

fn parse_text_payload(payload: &[u8]) -> Value {
    serde_json::from_slice(payload)
        .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(payload).into_owned()))
}

fn reference_id(value: &str) -> Option<&str> {
    let reference = value.strip_prefix('$')?;
    let reference = reference.strip_prefix('L').unwrap_or(reference);
    (!reference.is_empty() && reference.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then_some(reference)
}

fn find_profile<'a>(
    value: &'a Value,
    chunks: &'a HashMap<String, Value>,
    visited: &mut HashSet<String>,
    depth: usize,
) -> Option<&'a Value> {
    if depth > 64 {
        return None;
    }
    match value {
        Value::Object(object) => {
            if object.contains_key("studentCode")
                && object.contains_key("fullName")
                && object.contains_key("personal")
            {
                return Some(value);
            }
            object
                .values()
                .find_map(|child| find_profile(child, chunks, visited, depth + 1))
        }
        Value::Array(values) => values
            .iter()
            .find_map(|child| find_profile(child, chunks, visited, depth + 1)),
        Value::String(reference) => {
            let id = reference_id(reference)?;
            if !visited.insert(id.to_owned()) {
                return None;
            }
            let found = chunks
                .get(id)
                .and_then(|target| find_profile(target, chunks, visited, depth + 1));
            visited.remove(id);
            found
        }
        _ => None,
    }
}

fn resolve_value(
    value: &Value,
    chunks: &HashMap<String, Value>,
    visited: &mut HashSet<String>,
    depth: usize,
) -> Option<Value> {
    if depth > 64 {
        return None;
    }
    match value {
        Value::String(reference) => {
            let Some(id) = reference_id(reference) else {
                return Some(value.clone());
            };
            if !visited.insert(id.to_owned()) {
                return None;
            }
            let resolved = chunks
                .get(id)
                .and_then(|target| resolve_value(target, chunks, visited, depth + 1));
            visited.remove(id);
            resolved
        }
        Value::Array(values) => Some(Value::Array(
            values
                .iter()
                .filter_map(|child| resolve_value(child, chunks, visited, depth + 1))
                .collect(),
        )),
        Value::Object(object) => Some(Value::Object(
            object
                .iter()
                .filter_map(|(key, child)| {
                    resolve_value(child, chunks, visited, depth + 1)
                        .map(|child| (key.clone(), child))
                })
                .collect(),
        )),
        _ => Some(value.clone()),
    }
}

fn extract_base64(data: &str) -> Option<String> {
    let encoded = data
        .split_once(',')
        .map_or(data, |(_, encoded)| encoded)
        .to_owned();
    (!encoded.is_empty()).then_some(encoded)
}

fn apply_personal_fields(profile: &mut StudentProfile, personal: &Value) {
    let Some(personal_object) = personal.as_object() else {
        return;
    };
    let field = |name: &str| {
        personal_object
            .get(name)
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    if profile.full_name.is_none() {
        profile.full_name = field("full_name");
    }
    profile.gender = field("gender").or_else(|| profile.gender.clone());
    profile.date_of_birth = field("date_of_birth").or_else(|| profile.date_of_birth.clone());
    profile.place_of_birth = field("place_of_birth").or_else(|| profile.place_of_birth.clone());
    profile.ethnicity = field("ethnicity").or_else(|| profile.ethnicity.clone());
    profile.religion = field("religion").or_else(|| profile.religion.clone());
    profile.nationality = field("nationality").or_else(|| profile.nationality.clone());
    profile.marital_status = field("marital_status").or_else(|| profile.marital_status.clone());
    profile.school_email = field("school_email").or_else(|| profile.school_email.clone());
    profile.personal_email = field("personal_email").or_else(|| profile.personal_email.clone());
    profile.phone = field("phone").or_else(|| profile.phone.clone());
    profile.id_card_number = field("id_card_number").or_else(|| profile.id_card_number.clone());
    profile.id_card_issue_date =
        field("id_card_issue_date").or_else(|| profile.id_card_issue_date.clone());
    profile.id_card_issue_place =
        field("id_card_issue_place").or_else(|| profile.id_card_issue_place.clone());
    profile.passport_number = field("passport_number").or_else(|| profile.passport_number.clone());
    profile.passport_date = field("passport_date").or_else(|| profile.passport_date.clone());
    profile.passport_place = field("passport_place").or_else(|| profile.passport_place.clone());
    profile.permanent_address =
        field("permanent_address").or_else(|| profile.permanent_address.clone());
    profile.current_address = field("current_address").or_else(|| profile.current_address.clone());
}

fn extract_scan_item(value: &Value, chunks: &HashMap<String, Value>) -> Option<ProfileScanItem> {
    let object = value.as_object()?;
    let doc_type = object.get("type")?.as_str()?.to_owned();
    let label = object.get("label")?.as_str()?.to_owned();
    let review = object
        .get("review")
        .and_then(|v| resolve_value(v, chunks, &mut HashSet::new(), 0));
    let review_obj = review.as_ref().and_then(Value::as_object);
    let status = review_obj
        .and_then(|r| r.get("status"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let status_label = review_obj
        .and_then(|r| r.get("statusLabel"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let locked = object
        .get("locked")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let locked_reason = object
        .get("lockedReason")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let image_base64 = object
        .get("imageUrl")
        .and_then(|v| resolve_value(v, chunks, &mut HashSet::new(), 0))
        .and_then(|v| v.as_str().and_then(extract_base64));

    Some(ProfileScanItem {
        doc_type,
        label,
        status_label,
        status,
        locked,
        locked_reason,
        image_base64,
    })
}

fn upsert_scan_item(list: &mut Vec<ProfileScanItem>, item: ProfileScanItem) {
    if let Some(existing) = list.iter_mut().find(|x| x.doc_type == item.doc_type) {
        *existing = item;
    } else {
        list.push(item);
    }
}

fn merge_profile(target: &mut StudentProfile, incoming: StudentProfile) {
    if incoming.student_id.is_some() {
        target.student_id = incoming.student_id;
    }
    if incoming.student_code.is_some() {
        target.student_code = incoming.student_code;
    }
    if incoming.full_name.is_some() {
        target.full_name = incoming.full_name;
    }
    if incoming.avatar_base64.is_some() {
        target.avatar_base64 = incoming.avatar_base64;
    }
    if let Some(personal) = incoming.personal {
        apply_personal_fields(target, &personal);
        target.personal = Some(personal);
    }
    if incoming.membership.is_some() {
        target.membership = incoming.membership;
    }
    if incoming.bank.is_some() {
        target.bank = incoming.bank;
    }
    if incoming.background.is_some() {
        target.background = incoming.background;
    }
    if incoming.family.is_some() {
        target.family = incoming.family;
    }
    if incoming.academic.is_some() {
        target.academic = incoming.academic;
    }
    if incoming.health.is_some() {
        target.health = incoming.health;
    }
    if incoming.hobby.is_some() {
        target.hobby = incoming.hobby;
    }
    if incoming.rewards.is_some() {
        target.rewards = incoming.rewards;
    }
    for item in incoming.image_profile {
        upsert_scan_item(&mut target.image_profile, item);
    }
}

fn profile_has_content(profile: &StudentProfile) -> bool {
    profile.student_code.is_some()
        || profile.full_name.is_some()
        || profile.avatar_base64.is_some()
        || profile.personal.is_some()
        || profile.membership.is_some()
        || profile.bank.is_some()
        || profile.background.is_some()
        || profile.family.is_some()
        || profile.academic.is_some()
        || profile.health.is_some()
        || profile.hobby.is_some()
        || profile.rewards.is_some()
        || !profile.image_profile.is_empty()
}

fn extract_profile(raw: &Value, chunks: &HashMap<String, Value>) -> StudentProfile {
    // Resolve the profile root and its section references independently so delayed assets
    // do not block text fields or get copied into every progressive snapshot.
    let object = raw.as_object();
    let section = |name: &str| {
        let value = object?.get(name)?;
        resolve_value(value, chunks, &mut HashSet::new(), 0)
    };
    let personal = section("personal");
    let avatar_base64 = object
        .and_then(|object| object.get("avatarUrl"))
        .and_then(|value| resolve_value(value, chunks, &mut HashSet::new(), 0))
        .and_then(|value| value.as_str().and_then(extract_base64));
    let image_profile = object
        .and_then(|object| object.get("imageProfile"))
        .and_then(|value| resolve_value(value, chunks, &mut HashSet::new(), 0))
        .and_then(|value| value.as_array().cloned())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| extract_scan_item(item, chunks))
                .collect()
        })
        .unwrap_or_default();

    let mut profile = StudentProfile {
        student_id: object
            .and_then(|object| object.get("studentId"))
            .and_then(Value::as_u64),
        student_code: object
            .and_then(|object| object.get("studentCode"))
            .and_then(Value::as_str)
            .map(str::to_owned),
        full_name: object
            .and_then(|object| object.get("fullName"))
            .and_then(Value::as_str)
            .map(str::to_owned),
        avatar_base64,
        personal: personal.clone(),
        membership: section("membership"),
        bank: section("bank"),
        background: section("background"),
        family: section("family"),
        academic: section("academic"),
        health: section("health"),
        hobby: section("hobby"),
        rewards: section("rewards"),
        image_profile,
        ..Default::default()
    };
    if let Some(personal) = &personal {
        apply_personal_fields(&mut profile, personal);
    }
    profile
}

pub async fn fetch_profile(cookie: &str, updates: mpsc::Sender<StudentProfile>) -> Result<()> {
    let client = Client::builder()
        .build()
        .context("could not create the profile request client")?;
    let response = client
        .get(PROFILE_URL)
        .header("accept", "*/*")
        .header(
            "accept-language",
            "en-US,en;q=0.9,vi;q=0.8,vi-VN;q=0.7",
        )
        .header("rsc", "1")
        .header(
            "next-router-state-tree",
            "%5B%22%22%2C%7B%22children%22%3A%5B%22(portal)%22%2C%7B%22children%22%3A%5B%22sinh-vien%22%2C%7B%22children%22%3A%5B%22ho-so%22%2C%7B%22children%22%3A%5B%22__PAGE__%22%2C%7B%7D%2C%22%2Fsinh-vien%2Fho-so%22%2C%22refresh%22%5D%7D%2Cnull%2C%22refetch%22%5D%7D%5D%7D%5D%7D%5D",
        )
        .header("Referer", "https://portal.uit.edu.vn/trang-chu")
        .header("Cookie", cookie)
        .send()
        .await
        .context("could not request the student profile")?;
    if !response.status().is_success() {
        bail!("profile endpoint returned HTTP {}", response.status());
    }

    let mut stream = response.bytes_stream();
    let mut parser = FlightParser::default();
    let mut last_snapshot = None;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.context("could not read the student profile stream")?;
        for snapshot in parser.push_with_snapshots(&chunk)? {
            if last_snapshot.as_ref() == Some(&snapshot) {
                continue;
            }
            updates
                .send(snapshot.clone())
                .await
                .context("profile update receiver was closed")?;
            last_snapshot = Some(snapshot);
        }
    }
    parser.finish()?;
    if last_snapshot.is_none() {
        bail!("profile data was not present in the RSC response");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_split_length_framed_chunks_and_adjacent_line_frames() {
        let mut parser = FlightParser::default();
        let mut frames = parser.push(b"1:T").unwrap();
        assert!(frames.is_empty());
        frames.extend(parser.push(b"4,da").unwrap());
        assert!(frames.is_empty());
        frames.extend(parser.push(b"ta2:{\"ok\":true}\n").unwrap());

        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].0, "1");
        assert_eq!(frames[0].1, Value::String("data".to_owned()));
        assert_eq!(frames[1].0, "2");
        assert_eq!(frames[1].1["ok"], true);
        parser.finish().unwrap();
    }

    #[test]
    fn resolves_lazy_references_and_extracts_profile_fields_progressively() {
        let mut parser = FlightParser::default();
        parser
            .push(
                b"0:{\"profile\":\"$L2\"}\n2:{\"studentId\":42,\"studentCode\":\"S1\",\"fullName\":\"Student\",\"avatarUrl\":\"$3\",\"personal\":\"$4\",\"academic\":\"$5\"}\n",
            )
            .unwrap();
        let before_assets = parser.profile_snapshot().unwrap();
        assert_eq!(before_assets.student_code.as_deref(), Some("S1"));
        assert_eq!(before_assets.gender, None);
        assert_eq!(before_assets.avatar_base64, None);

        parser
            .push(
                b"3:T1,e4:{\"gender\":\"Nam\",\"date_of_birth\":\"01/01/2000\"}\n5:{\"class_name\":\"Test\"}\n",
            )
            .unwrap();
        let completed = parser.profile_snapshot().unwrap();
        assert_eq!(completed.gender.as_deref(), Some("Nam"));
        assert_eq!(completed.date_of_birth.as_deref(), Some("01/01/2000"));
        assert_eq!(completed.avatar_base64.as_deref(), Some("e"));
        assert_eq!(completed.academic.as_ref().unwrap()["class_name"], "Test");
    }

    #[test]
    fn emits_snapshots_when_profile_references_arrive_later() {
        let mut parser = FlightParser::default();
        let initial = parser
            .push_with_snapshots(
                b"2:{\"props\":{\"profile\":\"$L18\"}}\n18:{\"studentCode\":\"S1\",\"fullName\":\"Student\",\"personal\":\"$1a\",\"avatarUrl\":\"$19\"}\n",
            )
            .unwrap();
        assert_eq!(initial.len(), 1);
        assert_eq!(initial[0].gender, None);

        let updates = parser
            .push_with_snapshots(b"1a:{\"gender\":\"Nam\"}\n19:T4,QUJD\n")
            .unwrap();
        assert_eq!(updates.len(), 2);
        assert_eq!(updates[0].gender.as_deref(), Some("Nam"));
        assert_eq!(updates[0].avatar_base64, None);
        assert_eq!(updates[1].avatar_base64.as_deref(), Some("QUJD"));
    }

    #[test]
    fn emits_progressive_snapshots_before_root_profile_arrives() {
        let mut parser = FlightParser::default();
        let first = parser
            .push_with_snapshots(
                b"1a:{\"full_name\":\"Nguyen Van A\",\"id_card_number\":\"0123\",\"date_of_birth\":\"2008-09-28\",\"gender\":\"male\"}\n",
            )
            .unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].full_name.as_deref(), Some("Nguyen Van A"));
        assert_eq!(first[0].academic, None);

        let second = parser
            .push_with_snapshots(
                b"2c:{\"student_code\":\"26520293\",\"faculty_name\":\"KTMT\",\"major_name\":\"Ky thuat May tinh\"}\n",
            )
            .unwrap();
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].student_code.as_deref(), Some("26520293"));
        assert!(second[0].academic.is_some());
    }
}
