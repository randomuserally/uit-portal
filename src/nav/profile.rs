use std::collections::HashMap;

use anyhow::anyhow;
use gpui::{
    AnyElement, Context, IntoElement, MouseButton, Render, Window, div, prelude::*, px, rgb, rgba,
    svg,
};
use lucide_static_svg::Icon;
use serde_json::Value;
use tokio::sync::mpsc;

use crate::api::{
    auth,
    profile::{ProfileScanItem, StudentProfile},
};
use crate::pin_menu::pinnable;
use crate::ui_config::{PortalWidgetType, theme_colors};

const ACCENT_BLUE: u32 = 0x60a5fa;
const SUCCESS_GREEN: u32 = 0x34d399;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum ProfileTab {
    #[default]
    Personal,
    Family,
    Academic,
    Health,
    ScanDocs,
    Insurance,
    Rewards,
    Account,
}

impl ProfileTab {
    const ALL: [Self; 8] = [
        Self::Personal,
        Self::Family,
        Self::Academic,
        Self::Health,
        Self::ScanDocs,
        Self::Insurance,
        Self::Rewards,
        Self::Account,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Personal => "Cá nhân",
            Self::Family => "Gia đình",
            Self::Academic => "Học vụ",
            Self::Health => "Sức khỏe",
            Self::ScanDocs => "Hồ sơ scan",
            Self::Insurance => "BHYT",
            Self::Rewards => "Khen thưởng",
            Self::Account => "Tài khoản",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum AddressMode {
    #[default]
    AfterMerger,
    BeforeMerger,
}

#[derive(Clone, Copy)]
enum FieldBadge {
    Locked,
    None,
}

pub struct ProfilePage {
    profile: Option<StudentProfile>,
    loading: bool,
    started: bool,
    error: Option<String>,
    request_id: u64,
    active_tab: ProfileTab,
    fields: HashMap<String, String>,
    bool_fields: HashMap<String, bool>,
    perm_addr_mode: AddressMode,
    curr_addr_mode: AddressMode,
    father_addr_mode: AddressMode,
    mother_addr_mode: AddressMode,
}

impl ProfilePage {
    pub fn new(_: &mut Context<Self>) -> Self {
        Self {
            profile: None,
            loading: false,
            started: false,
            error: None,
            request_id: 0,
            active_tab: ProfileTab::Personal,
            fields: HashMap::new(),
            bool_fields: HashMap::new(),
            perm_addr_mode: AddressMode::AfterMerger,
            curr_addr_mode: AddressMode::AfterMerger,
            father_addr_mode: AddressMode::AfterMerger,
            mother_addr_mode: AddressMode::AfterMerger,
        }
    }

    pub fn is_loading(&self) -> bool {
        self.loading
    }

    pub fn profile(&self) -> Option<&StudentProfile> {
        self.profile.as_ref()
    }

    pub fn load_if_idle(&mut self, cx: &mut Context<Self>) {
        if self.started {
            return;
        }
        self.started = true;
        self.request_id = self.request_id.wrapping_add(1);
        let request_id = self.request_id;
        self.loading = true;
        self.error = None;
        cx.notify();

        let (updates_tx, mut updates_rx) = mpsc::channel(8);
        let fetch_result = match auth::run_on_tokio(async move {
            let session = auth::load_session()?.ok_or_else(|| {
                anyhow!("No saved UIT session is available in the system keyring")
            })?;
            crate::api::profile::fetch_profile(&session.cookies, updates_tx).await
        }) {
            Ok(receiver) => receiver,
            Err(error) => {
                self.loading = false;
                self.started = false;
                self.error = Some(format!("Could not start profile loading: {error:#}"));
                cx.notify();
                return;
            }
        };

        cx.spawn(async move |this, cx| {
            while let Some(snapshot) = updates_rx.recv().await {
                let keep_listening = match this.update(cx, |page, cx| {
                    if page.request_id != request_id {
                        return false;
                    }
                    page.apply_snapshot(snapshot);
                    cx.notify();
                    true
                }) {
                    Ok(keep_listening) => keep_listening,
                    Err(_) => return,
                };
                if !keep_listening {
                    return;
                }
            }

            let result = match fetch_result.await {
                Ok(result) => result,
                Err(error) => Err(anyhow!("profile worker stopped unexpectedly: {error}")),
            };
            let _ = this.update(cx, |page, cx| {
                if page.request_id != request_id {
                    return;
                }
                page.loading = false;
                if let Err(error) = result {
                    page.started = false;
                    page.error = Some(format!("Could not load student profile: {error:#}"));
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn reset_if_loaded(&mut self, cx: &mut Context<Self>) {
        if !self.started {
            return;
        }
        self.request_id = self.request_id.wrapping_add(1);
        self.profile = None;
        self.loading = false;
        self.started = false;
        self.error = None;
        self.fields.clear();
        self.bool_fields.clear();
        cx.notify();
    }

    fn apply_snapshot(&mut self, snapshot: StudentProfile) {
        self.sync_fields_from_profile(&snapshot);
        self.profile = Some(snapshot);
    }

    fn set_field_str(&mut self, key: &str, val: Option<&str>) {
        if let Some(val) = val
            && !val.is_empty()
        {
            self.fields.insert(key.to_owned(), val.to_owned());
        }
    }

    fn set_field_val(&mut self, key: &str, val: Option<&Value>) {
        if let Some(text) = value_to_display(val) {
            self.fields.insert(key.to_owned(), text);
        }
    }

    fn set_bool_val(&mut self, key: &str, val: Option<bool>) {
        if let Some(val) = val {
            self.bool_fields.insert(key.to_owned(), val);
        }
    }

    fn sync_fields_from_profile(&mut self, profile: &StudentProfile) {
        self.set_field_str("student_code", profile.student_code.as_deref());
        self.set_field_str("full_name", profile.full_name.as_deref());

        if let Some(p) = profile.personal.as_ref().and_then(Value::as_object) {
            self.set_field_str(
                "personal.full_name",
                p.get("full_name")
                    .and_then(Value::as_str)
                    .or(profile.full_name.as_deref()),
            );
            let gender = p.get("gender").and_then(Value::as_str).map(|g| match g {
                "male" => "Nam",
                "female" => "Nữ",
                other => other,
            });
            self.set_field_str("personal.gender", gender);
            let dob = p
                .get("date_of_birth")
                .and_then(Value::as_str)
                .map(format_date_string);
            self.set_field_str("personal.date_of_birth", dob.as_deref());
            self.set_field_val("personal.ethnicity", p.get("ethnicity"));
            self.set_field_val("personal.religion", p.get("religion"));
            self.set_field_val("personal.nationality", p.get("nationality"));
            self.set_field_val("personal.know_uit_via", p.get("know_uit_via"));
            self.set_field_val(
                "personal.admission_reason_survey",
                p.get("admission_reason_survey"),
            );
            let marital = p
                .get("marital_status")
                .and_then(Value::as_str)
                .map(|m| match m {
                    "single" => "Độc thân",
                    "married" => "Đã kết hôn",
                    other => other,
                });
            self.set_field_str("personal.marital_status", marital);
            self.set_field_val("personal.school_email", p.get("school_email"));
            self.set_field_val("personal.personal_email", p.get("personal_email"));
            self.set_field_val("personal.phone", p.get("phone"));
            self.set_field_val("personal.fb_address", p.get("fb_address"));
            self.set_field_val("personal.place_of_birth", p.get("place_of_birth"));
            self.set_field_val("personal.id_card_number", p.get("id_card_number"));
            let id_date = p
                .get("id_card_issue_date")
                .and_then(Value::as_str)
                .map(format_date_string);
            self.set_field_str("personal.id_card_issue_date", id_date.as_deref());
            self.set_field_val("personal.id_card_issue_place", p.get("id_card_issue_place"));
            self.set_field_val("personal.passport_number", p.get("passport_number"));
            let pass_date = p
                .get("passport_date")
                .and_then(Value::as_str)
                .map(format_date_string);
            self.set_field_str("personal.passport_date", pass_date.as_deref());
            self.set_field_val("personal.passport_place", p.get("passport_place"));

            sync_address_fields("perm_new", p.get("permanent_address_new"), &mut self.fields);
            sync_address_fields("perm_old", p.get("permanent_address_old"), &mut self.fields);
            sync_address_fields("curr_new", p.get("present_address_new"), &mut self.fields);
            sync_address_fields("curr_old", p.get("present_address_old"), &mut self.fields);
            sync_address_fields("pob_new", p.get("pob_address_new"), &mut self.fields);
        }

        if let Some(m) = profile.membership.as_ref().and_then(Value::as_object) {
            self.set_bool_val(
                "membership.member_status",
                m.get("member_status").and_then(Value::as_bool),
            );
            let member_date = m
                .get("member_date")
                .and_then(Value::as_str)
                .map(format_date_string);
            self.set_field_str("membership.member_date", member_date.as_deref());
            self.set_bool_val(
                "membership.party_member_status",
                m.get("party_member_status").and_then(Value::as_bool),
            );
            let party_date = m
                .get("party_member_date")
                .and_then(Value::as_str)
                .map(format_date_string);
            self.set_field_str("membership.party_member_date", party_date.as_deref());
            self.set_field_val("membership.highest_position", m.get("highest_position"));
            self.set_field_val(
                "membership.education_and_work_history",
                m.get("education_and_work_history"),
            );
            self.set_field_val(
                "membership.achievements_and_awards",
                m.get("achievements_and_awards"),
            );
        }

        if let Some(b) = profile.bank.as_ref().and_then(Value::as_object) {
            self.set_field_val("bank.bank_name", b.get("bank_name"));
            self.set_field_val("bank.account_number", b.get("account_number"));
            self.set_field_val("bank.branch", b.get("branch"));
        }

        if let Some(bg) = profile.background.as_ref().and_then(Value::as_object) {
            self.set_field_val(
                "background.priority_household_type",
                bg.get("priority_household_type"),
            );
            self.set_field_val("background.detailed_object", bg.get("detailed_object"));
            self.set_field_val("background.background", bg.get("background"));
            self.set_field_val("background.student_area", bg.get("student_area"));
            self.set_field_val("background.policy", bg.get("policy"));
        }

        if let Some(f) = profile.family.as_ref().and_then(Value::as_object) {
            sync_parent_fields(
                "family.father",
                f.get("father"),
                &mut self.fields,
                &mut self.bool_fields,
            );
            sync_parent_fields(
                "family.mother",
                f.get("mother"),
                &mut self.fields,
                &mut self.bool_fields,
            );
            if let Some(father) = f.get("father").and_then(Value::as_object) {
                sync_address_fields(
                    "father_new",
                    father.get("permanent_address_new"),
                    &mut self.fields,
                );
                sync_address_fields(
                    "father_old",
                    father.get("permanent_address_old"),
                    &mut self.fields,
                );
            }
            if let Some(mother) = f.get("mother").and_then(Value::as_object) {
                sync_address_fields(
                    "mother_new",
                    mother.get("permanent_address_new"),
                    &mut self.fields,
                );
                sync_address_fields(
                    "mother_old",
                    mother.get("permanent_address_old"),
                    &mut self.fields,
                );
            }
            self.set_field_val(
                "family.siblings_information",
                f.get("siblings_information"),
            );
            if let Some(contacts) = f.get("notice_contacts").and_then(Value::as_array)
                && !contacts.is_empty()
            {
                let summary = contacts
                    .iter()
                    .filter_map(|c| serde_json::to_string(c).ok())
                    .collect::<Vec<_>>()
                    .join("\n");
                self.fields
                    .insert("family.notice_contacts".to_owned(), summary);
            }
        }

        if let Some(a) = profile.academic.as_ref().and_then(Value::as_object) {
            self.set_field_val("academic.student_code", a.get("student_code"));
            self.set_field_val("academic.cohort_label", a.get("cohort_label"));
            self.set_field_val("academic.year_of_admission", a.get("year_of_admission"));
            self.set_field_val("academic.faculty_name", a.get("faculty_name"));
            self.set_field_val("academic.major_name", a.get("major_name"));
            self.set_field_val("academic.specialization", a.get("specialization"));
            self.set_field_val("academic.type_of_training", a.get("type_of_training"));
            self.set_field_val("academic.training_program", a.get("training_program"));
            self.set_field_val("academic.class_name", a.get("class_name"));
            let admission_type = a
                .get("pre_university_program_check")
                .and_then(Value::as_str)
                .map(|v| match v {
                    "official" => "Chính thức",
                    other => other,
                });
            self.set_field_str("academic.pre_university_program_check", admission_type);
            if let Some(gpa) = a.get("current_gpa").and_then(Value::as_f64) {
                self.fields
                    .insert("academic.current_gpa".to_owned(), format!("{gpa:.2}"));
            }
            self.set_field_val("academic.passed_credits", a.get("passed_credits"));
            self.set_field_val(
                "academic.total_program_credits",
                a.get("total_program_credits"),
            );
            self.set_field_val("academic.learned_year", a.get("learned_year"));
            self.set_field_val(
                "academic.expected_graduation_year",
                a.get("expected_graduation_year"),
            );
            let debt = a
                .get("tuition_debt")
                .and_then(Value::as_str)
                .map(|v| match v {
                    "no" => "Không ghi nhận — xem chi tiết tại trang Học phí",
                    other => other,
                });
            self.set_field_str("academic.tuition_debt", debt);
            self.set_field_val("academic.enrollment_status", a.get("enrollment_status"));
        }

        if let Some(h) = profile.health.as_ref().and_then(Value::as_object) {
            self.set_field_val("health.height_cm", h.get("height_cm"));
            self.set_field_val("health.weight_kg", h.get("weight_kg"));
            self.set_field_val("health.blood_type", h.get("blood_type"));
            self.set_field_val("health.blood_pressure", h.get("blood_pressure"));
            self.set_field_val("health.vision", h.get("vision"));
            self.set_field_val(
                "health.general_health_status",
                h.get("general_health_status"),
            );
            let mental = h
                .get("mental_health_status")
                .and_then(Value::as_str)
                .map(|v| match v {
                    "normal" => "Bình thường",
                    other => other,
                });
            self.set_field_str("health.mental_health_status", mental);
            self.set_field_val(
                "health.family_medical_history",
                h.get("family_medical_history"),
            );
            self.set_field_val(
                "health.personal_medical_history",
                h.get("personal_medical_history"),
            );
            self.set_field_val("health.health_note", h.get("health_note"));
            self.set_field_val(
                "health.registered_healthcare_facility",
                h.get("registered_healthcare_facility"),
            );
            self.set_bool_val(
                "health.neurological_disease",
                h.get("neurological_disease").and_then(Value::as_bool),
            );
            self.set_bool_val(
                "health.heart_disease",
                h.get("heart_disease").and_then(Value::as_bool),
            );
            self.set_bool_val(
                "health.digestive_disease",
                h.get("digestive_disease").and_then(Value::as_bool),
            );
            self.set_bool_val(
                "health.surgical_intervention",
                h.get("surgical_intervention").and_then(Value::as_bool),
            );
            self.set_bool_val(
                "health.vaccinated",
                h.get("vaccinated").and_then(Value::as_bool),
            );
        }

        if let Some(hb) = profile.hobby.as_ref().and_then(Value::as_object) {
            self.set_field_val("hobby.instrument_name", hb.get("instrument_name"));
            self.set_field_val("hobby.music_achievements", hb.get("music_achievements"));
            self.set_field_val("hobby.sports_achievements", hb.get("sports_achievements"));
            self.set_bool_val(
                "hobby.likes_music",
                hb.get("likes_music")
                    .and_then(Value::as_str)
                    .map(|v| v == "yes"),
            );
            self.set_bool_val(
                "hobby.plays_instrument",
                hb.get("plays_instrument")
                    .and_then(Value::as_str)
                    .map(|v| v == "yes"),
            );
        }
    }

    fn field_value(&self, key: &str) -> String {
        self.fields.get(key).cloned().unwrap_or_default()
    }

    fn bool_value(&self, key: &str) -> bool {
        self.bool_fields.get(key).copied().unwrap_or(false)
    }
}

impl Render for ProfilePage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut root = div()
            .id("profile-page-root")
            .w_full()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .font_family("Be Vietnam Pro")
            .text_color(rgb(theme_colors().text));

        root = root.child(pinnable(
            self.render_top_bar(cx),
            PortalWidgetType::StudentHeader,
            "Thẻ sinh viên",
        ));

        root = root.child(
            div()
                .w_full()
                .min_w_0()
                .px(px(16.0))
                .py(px(14.0))
                .bg(rgba(0x7f1d1d44))
                .border_1()
                .border_color(rgb(0xef4444))
                .rounded(px(10.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .text_size(px(12.5))
                .text_color(rgb(0xfca5a5))
                .child(
                    div()
                        .w_full()
                        .child("VÌ LÝ DO PHÁP LÝ VÀ NHẰM ĐẢM BẢO AN TOÀN, BẢO MẬT CŨNG NHƯ QUYỀN RIÊNG TƯ ĐỐI VỚI DỮ LIỆU CÁ NHÂN, THÔNG TIN NÀY KHÔNG ĐƯỢC PHÉP CHỈNH SỬA HOẶC CẬP NHẬT TRỰC TIẾP THÔNG QUA CỔNG THÔNG TIN NÀY."),
                )
                .child(
                    div()
                        .w_full()
                        .child("VUI LÒNG TRUY CẬP CỔNG THÔNG TIN CHÍNH THỨC (PORTAL GỐC) ĐỂ THỰC HIỆN CÁC THAO TÁC CHỈNH SỬA, CẬP NHẬT THÔNG TIN THEO ĐÚNG QUY TRÌNH."),
                )
                .child(
                    div()
                        .w_full()
                        .pt(px(2.0))
                        .flex()
                        .items_center()
                        .child(
                            div()
                                .id("profile-portal-link")
                                .px(px(12.0))
                                .py(px(6.0))
                                .rounded(px(6.0))
                                .bg(rgba(0x991b1b66))
                                .border_1()
                                .border_color(rgb(0xf87171))
                                .text_size(px(12.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(0xfee2e2))
                                .cursor_pointer()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                    cx.open_url("https://portal.uit.edu.vn/sinh-vien/ho-so");
                                })
                                .child("Mở Hồ sơ Sinh viên — Cổng thông tin UIT ↗"),
                        ),
                ),
        );

        if let Some(error) = &self.error {
            root = root.child(
                div()
                    .w_full()
                    .p(px(14.0))
                    .bg(rgba(0x7f1d1d44))
                    .border_1()
                    .border_color(rgb(0xef4444))
                    .rounded(px(10.0))
                    .text_size(px(13.0))
                    .text_color(rgb(0xfca5a5))
                    .child(error.clone()),
            );
        }

        let body = match self.active_tab {
            ProfileTab::Personal => self.render_personal_tab(cx),
            ProfileTab::Family => self.render_family_tab(cx),
            ProfileTab::Academic => self.render_academic_tab(),
            ProfileTab::Health => self.render_health_tab(),
            ProfileTab::ScanDocs => self.render_scan_tab(),
            ProfileTab::Insurance => self.render_insurance_tab(),
            ProfileTab::Rewards => self.render_rewards_tab(),
            ProfileTab::Account => self.render_account_tab(),
        };

        root.child(body)
    }
}

impl ProfilePage {
    fn render_top_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let has_profile = self.profile.is_some();

        div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(4.0))
                    .p(px(4.0))
                    .bg(rgba(crate::ui_config::surface_rgba(theme_colors().panel)))
                    .border_1()
                    .border_color(rgb(theme_colors().border))
                    .rounded(px(10.0))
                    .children(ProfileTab::ALL.into_iter().map(|tab| {
                        let active = tab == self.active_tab;
                        div()
                            .id(("profile-tab", tab as usize))
                            .px(px(14.0))
                            .py(px(6.0))
                            .rounded(px(7.0))
                            .text_size(px(13.0))
                            .font_weight(if active {
                                gpui::FontWeight::SEMIBOLD
                            } else {
                                gpui::FontWeight::MEDIUM
                            })
                            .bg(if active {
                                rgb(theme_colors().border)
                            } else {
                                rgba(0x00000000)
                            })
                            .text_color(rgb(if active { theme_colors().text } else { theme_colors().muted }))
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.active_tab = tab;
                                    cx.notify();
                                }),
                            )
                            .child(tab.label())
                    })),
            )
            .when(self.loading, |this| {
                this.child(
                    div()
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(px(8.0))
                        .bg(rgba(crate::ui_config::surface_rgba(theme_colors().panel)))
                        .border_1()
                        .border_color(rgb(theme_colors().border))
                        .text_size(px(12.0))
                        .text_color(rgb(ACCENT_BLUE))
                        .child(if has_profile {
                            "Đang tải thêm…"
                        } else {
                            "Đang tải hồ sơ…"
                        }),
                )
            })
            .into_any_element()
    }

    fn render_personal_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut col = div().w_full().flex().flex_col().gap(px(16.0));

        // 1. Thông tin cá nhân
        col = col.child(
            section_card(
                Icon::Users,
                "Thông tin cá nhân",
                "Thông tin hiển thị ở chế độ chỉ đọc. Vui lòng cập nhật trên website cổng thông tin chính thức.",
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(row_3(vec![
                        self.readonly_field("personal.full_name", "HỌ VÀ TÊN", FieldBadge::Locked, false),
                        self.readonly_field("personal.gender", "GIỚI TÍNH", FieldBadge::Locked, false),
                        self.readonly_field("personal.date_of_birth", "NGÀY SINH", FieldBadge::Locked, false),
                    ]))
                    .child(row_3(vec![
                        self.readonly_field("personal.ethnicity", "DÂN TỘC", FieldBadge::Locked, false),
                        self.readonly_field("personal.religion", "TÔN GIÁO", FieldBadge::Locked, false),
                        self.readonly_field("personal.nationality", "QUỐC TỊCH", FieldBadge::Locked, false),
                    ]))
                    .child(row_3(vec![
                        self.readonly_field(
                            "personal.know_uit_via",
                            "BẠN BIẾT ĐẾN TRƯỜNG QUA",
                            FieldBadge::Locked,
                            false,
                        ),
                        self.readonly_field(
                            "personal.admission_reason_survey",
                            "LÝ DO BẠN CHỌN TRƯỜNG",
                            FieldBadge::Locked,
                            false,
                        ),
                        div()
                            .flex_1()
                            .min_w(px(220.0))
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(self.readonly_field(
                                "personal.marital_status",
                                "TÌNH TRẠNG HÔN NHÂN",
                                FieldBadge::Locked,
                                false,
                            ))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(rgb(theme_colors().muted))
                                    .child("Chọn \"Kết hôn\" trên website rồi khai thông tin vợ/chồng ở tab Gia đình."),
                            )
                            .into_any_element(),
                    ]))
                    .child(row_3(vec![
                        self.readonly_field("personal.school_email", "EMAIL TRƯỜNG", FieldBadge::Locked, false),
                        self.readonly_field("personal.personal_email", "EMAIL CÁ NHÂN", FieldBadge::Locked, false),
                        self.readonly_field("personal.phone", "SỐ ĐIỆN THOẠI", FieldBadge::Locked, false),
                    ]))
                    .child(row_3(vec![
                        self.readonly_field("personal.fb_address", "FACEBOOK", FieldBadge::Locked, false),
                        spacer_col(),
                        spacer_col(),
                    ])),
            ),
        );

        // 2. Hộ khẩu thường trú
        let perm_mode = self.perm_addr_mode;
        col = col.child(self.render_address_card(
            "perm",
            "Hộ khẩu thường trú",
            "Theo CCCD / Sổ hộ khẩu. Chuyển tab để xem địa giới trước hoặc sau sáp nhập HC.",
            perm_mode,
            true,
            cx.listener(|this, _, _, cx| {
                this.perm_addr_mode = AddressMode::AfterMerger;
                cx.notify();
            }),
            cx.listener(|this, _, _, cx| {
                this.perm_addr_mode = AddressMode::BeforeMerger;
                cx.notify();
            }),
        ));

        // 3. Địa chỉ tạm trú / hiện trú
        let curr_mode = self.curr_addr_mode;
        col = col.child(self.render_address_card(
            "curr",
            "Địa chỉ tạm trú / hiện trú",
            "Nơi đang ở để liên hệ trực tiếp. Có thể là KTX, nhà trọ, nhà người thân.",
            curr_mode,
            true,
            cx.listener(|this, _, _, cx| {
                this.curr_addr_mode = AddressMode::AfterMerger;
                cx.notify();
            }),
            cx.listener(|this, _, _, cx| {
                this.curr_addr_mode = AddressMode::BeforeMerger;
                cx.notify();
            }),
        ));

        // 4. Nơi sinh
        let pob_text = self.field_value("personal.place_of_birth");
        col = col.child(
            section_card(
                Icon::MapPin,
                "Nơi sinh",
                "Theo Giấy khai sinh, khai theo địa giới SAU sáp nhập (phường/xã và tỉnh/thành hiện nay).",
            )
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(rgb(theme_colors().muted))
                    .child(format!(
                        "Đang ghi nhận: {}",
                        if pob_text.is_empty() { "—" } else { &pob_text }
                    )),
            )
            .child(row_3(vec![
                self.readonly_field("pob_new.countryName", "QUỐC GIA", FieldBadge::Locked, false),
                self.readonly_field(
                    "pob_new.stateName",
                    "TỈNH / THÀNH PHỐ (MỚI)",
                    FieldBadge::Locked,
                    false,
                ),
                self.readonly_field(
                    "pob_new.wardName",
                    "PHƯỜNG / XÃ (MỚI)",
                    FieldBadge::Locked,
                    false,
                ),
            ])),
        );

        // 5. Giấy tờ tùy thân
        col = col.child(
            section_card(
                Icon::CreditCard,
                "Giấy tờ tùy thân",
                "CCCD do P.ĐT cấp lại theo định kỳ — hộ chiếu khai báo trên cổng thông tin.",
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(row_3(vec![
                        self.readonly_field("personal.id_card_number", "SỐ CCCD/CC", FieldBadge::Locked, false),
                        self.readonly_field("personal.id_card_issue_date", "NGÀY CẤP", FieldBadge::Locked, false),
                        self.readonly_field("personal.id_card_issue_place", "NƠI CẤP", FieldBadge::Locked, false),
                    ]))
                    .child(row_3(vec![
                        self.readonly_field("personal.passport_number", "SỐ HỘ CHIẾU", FieldBadge::Locked, false),
                        self.readonly_field("personal.passport_date", "NGÀY CẤP HỘ CHIẾU", FieldBadge::Locked, false),
                        self.readonly_field("personal.passport_place", "NƠI CẤP HỘ CHIẾU", FieldBadge::Locked, false),
                    ])),
            ),
        );

        // 6. Đoàn – Đảng – Quá trình công tác
        col = col.child(
            section_card(
                Icon::FileText,
                "Đoàn – Đảng – Quá trình công tác",
                "Thông tin đoàn viên / đảng viên + quá trình công tác. Hệ thống sẽ in ra biểu mẫu Lý lịch SV.",
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(row_2(vec![
                        self.readonly_checkbox_card(
                            "membership.member_status",
                            "Đoàn viên",
                            "Đánh dấu nếu đã được kết nạp Đoàn TNCS HCM.",
                        ),
                        self.readonly_field("membership.member_date", "NGÀY VÀO ĐOÀN", FieldBadge::Locked, false),
                    ]))
                    .child(row_2(vec![
                        self.readonly_checkbox_card(
                            "membership.party_member_status",
                            "Đảng viên",
                            "Đánh dấu nếu đã được kết nạp Đảng CSVN.",
                        ),
                        self.readonly_field("membership.party_member_date", "NGÀY VÀO ĐẢNG", FieldBadge::Locked, false),
                    ]))
                    .child(self.readonly_field(
                        "membership.highest_position",
                        "CHỨC VỤ CAO NHẤT ĐÃ GIỮ",
                        FieldBadge::Locked,
                        false,
                    ))
                    .child(self.readonly_field(
                        "membership.education_and_work_history",
                        "QUÁ TRÌNH HỌC TẬP & CÔNG TÁC",
                        FieldBadge::Locked,
                        true,
                    ))
                    .child(self.readonly_field(
                        "membership.achievements_and_awards",
                        "KHEN THƯỞNG - KỶ LUẬT",
                        FieldBadge::Locked,
                        true,
                    )),
            ),
        );

        // 7. Tài khoản ngân hàng
        col = col.child(
            section_card(
                Icon::Wallet,
                "Tài khoản ngân hàng",
                "Dùng cho hoàn học phí, chi học bổng. Cập nhật trên cổng thông tin chính thức.",
            )
            .child(row_3(vec![
                self.readonly_field("bank.bank_name", "NGÂN HÀNG", FieldBadge::Locked, false),
                self.readonly_field("bank.account_number", "SỐ TÀI KHOẢN", FieldBadge::Locked, false),
                self.readonly_field("bank.branch", "CHI NHÁNH", FieldBadge::Locked, false),
            ])),
        );

        // 8. Đối tượng / Xuất thân
        col = col.child(
            section_card(
                Icon::Landmark,
                "Đối tượng / Xuất thân",
                "Phục vụ chính sách miễn giảm học phí, học bổng KKHT. Thông tin do P.CTSV xác minh.",
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(row_3(vec![
                        self.readonly_field(
                            "background.priority_household_type",
                            "ĐỐI TƯỢNG ƯU TIÊN",
                            FieldBadge::Locked,
                            false,
                        ),
                        self.readonly_field(
                            "background.detailed_object",
                            "CHI TIẾT ĐỐI TƯỢNG",
                            FieldBadge::Locked,
                            false,
                        ),
                        self.readonly_field("background.background", "XUẤT THÂN", FieldBadge::Locked, false),
                    ]))
                    .child(row_3(vec![
                        self.readonly_field("background.student_area", "KHU VỰC TUYỂN SINH", FieldBadge::Locked, false),
                        self.readonly_field("background.policy", "DIỆN CHÍNH SÁCH", FieldBadge::Locked, false),
                        spacer_col(),
                    ]))
                    .child(
                        div()
                            .w_full()
                            .px(px(12.0))
                            .py(px(10.0))
                            .bg(rgb(theme_colors().input))
                            .border_1()
                            .border_color(rgb(theme_colors().border))
                            .rounded(px(8.0))
                            .text_size(px(12.0))
                            .text_color(rgb(theme_colors().muted))
                            .child("Có thay đổi (kết hôn, mất, thay đổi đối tượng ưu tiên, ...)? Vui lòng nộp Giấy chứng nhận tương ứng trên website cổng thông tin để P.CTSV cập nhật."),
                    ),
            ),
        );

        col.into_any_element()
    }

    fn render_family_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let father_mode = self.father_addr_mode;
        let mother_mode = self.mother_addr_mode;

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(row_2(vec![
                self.render_parent_card("family.father", "Thông tin cha", "Cha đã mất / không có"),
                self.render_parent_card("family.mother", "Thông tin mẹ", "Mẹ đã mất / không có"),
            ]))
            .child(row_2(vec![
                self.render_address_card(
                    "father",
                    "Hộ khẩu thường trú – Bố",
                    "Theo CCCD / Sổ hộ khẩu của bố. Có 2 tab trước / sau sáp nhập HC.",
                    father_mode,
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.father_addr_mode = AddressMode::AfterMerger;
                        cx.notify();
                    }),
                    cx.listener(|this, _, _, cx| {
                        this.father_addr_mode = AddressMode::BeforeMerger;
                        cx.notify();
                    }),
                ),
                self.render_address_card(
                    "mother",
                    "Hộ khẩu thường trú – Mẹ",
                    "Theo CCCD / Sổ hộ khẩu của mẹ. Có 2 tab trước / sau sáp nhập HC.",
                    mother_mode,
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.mother_addr_mode = AddressMode::AfterMerger;
                        cx.notify();
                    }),
                    cx.listener(|this, _, _, cx| {
                        this.mother_addr_mode = AddressMode::BeforeMerger;
                        cx.notify();
                    }),
                ),
            ]))
            .child(
                section_card(
                    Icon::Phone,
                    "Người báo tin / Liên hệ khẩn cấp",
                    "Đợt này chưa mở cho SV cập nhật danh sách báo tin. Liên hệ P.CTSV nếu thay đổi.",
                )
                .child(self.readonly_field(
                    "family.notice_contacts",
                    "THÔNG TIN LIÊN HỆ KHẨN CẤP",
                    FieldBadge::Locked,
                    true,
                )),
            )
            .child(
                section_card(
                    Icon::Users,
                    "Anh chị em ruột",
                    "Liệt kê họ tên, năm sinh, nghề nghiệp / nơi học.",
                )
                .child(self.readonly_field(
                    "family.siblings_information",
                    "THÔNG TIN ANH CHỊ EM",
                    FieldBadge::Locked,
                    true,
                )),
            )
            .into_any_element()
    }

    fn render_parent_card(&self, prefix: &str, title: &str, deceased_label: &str) -> AnyElement {
        let name = self.field_value(&format!("{prefix}.full_name"));
        let occupation = self.field_value(&format!("{prefix}.occupation"));
        let nationality = self.field_value(&format!("{prefix}.nationality"));
        let ethnicity = self.field_value(&format!("{prefix}.ethnicity"));
        let initials = initials_of(&name);

        section_card(
            Icon::User,
            title,
            "Thông tin nhân thân — dùng cho liên hệ khi cần và in trong Lý lịch SV.",
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(
                    div()
                        .w(px(42.0))
                        .h(px(42.0))
                        .rounded(px(21.0))
                        .bg(rgb(theme_colors().border))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(14.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(rgb(ACCENT_BLUE))
                        .child(initials),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(if name.is_empty() {
                                    "—".to_owned()
                                } else {
                                    name.clone()
                                }),
                        )
                        .when(!occupation.is_empty(), |this| {
                            this.child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(rgb(theme_colors().muted))
                                    .child(occupation),
                            )
                        })
                        .child(
                            div()
                                .flex()
                                .gap(px(6.0))
                                .when(!nationality.is_empty(), |this| {
                                    this.child(small_pill(&nationality))
                                })
                                .when(!ethnicity.is_empty(), |this| {
                                    this.child(small_pill(&ethnicity))
                                }),
                        ),
                ),
        )
        .child(self.readonly_checkbox_card(
            &format!("{prefix}.is_deceased_or_unknown"),
            deceased_label,
            "Đã khai — khoá theo cấu hình, không sửa được.",
        ))
        .child(row_3(vec![
            self.readonly_field(&format!("{prefix}.full_name"), "HỌ VÀ TÊN", FieldBadge::Locked, false),
            self.readonly_field(&format!("{prefix}.phone"), "SỐ ĐIỆN THOẠI", FieldBadge::Locked, false),
            self.readonly_field(&format!("{prefix}.email"), "EMAIL", FieldBadge::Locked, false),
        ]))
        .child(row_3(vec![
            self.readonly_field(&format!("{prefix}.nationality"), "QUỐC TỊCH", FieldBadge::Locked, false),
            self.readonly_field(&format!("{prefix}.ethnicity"), "DÂN TỘC", FieldBadge::Locked, false),
            self.readonly_field(&format!("{prefix}.religion"), "TÔN GIÁO", FieldBadge::Locked, false),
        ]))
        .child(self.readonly_field(
            &format!("{prefix}.occupation"),
            "NGHỀ NGHIỆP",
            FieldBadge::Locked,
            false,
        ))
        .child(self.readonly_field(
            &format!("{prefix}.eps_activities"),
            "HĐ KINH TẾ / CHÍNH TRỊ / XÃ HỘI",
            FieldBadge::Locked,
            false,
        ))
        .child(self.readonly_field(
            &format!("{prefix}.pre_30041975"),
            "TRƯỚC 30/04/1975",
            FieldBadge::Locked,
            false,
        ))
        .child(self.readonly_field(
            &format!("{prefix}.post_30041975"),
            "SAU 30/04/1975 ĐẾN NAY",
            FieldBadge::Locked,
            true,
        ))
        .into_any_element()
    }

    fn render_academic_tab(&self) -> AnyElement {
        let passed_str = self.field_value("academic.passed_credits");
        let total_str = self.field_value("academic.total_program_credits");
        let passed: f32 = passed_str.parse().unwrap_or(0.0);
        let total: f32 = total_str.parse().unwrap_or(0.0);
        let pct = if total > 0.0 {
            (passed / total * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        };
        let status_text = self.field_value("academic.enrollment_status");

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                section_card(
                    Icon::GraduationCap,
                    "Thông tin học vụ",
                    "Dữ liệu chỉ hiển thị, do Phòng Đào tạo quản lý. Sai sót vui lòng liên hệ P.ĐT.",
                )
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .child(self.academic_row("MÃ SINH VIÊN", "academic.student_code"))
                        .child(self.academic_row("KHÓA", "academic.cohort_label"))
                        .child(self.academic_row("NĂM TRÚNG TUYẾN", "academic.year_of_admission"))
                        .child(self.academic_row("KHOA", "academic.faculty_name"))
                        .child(self.academic_row("NGÀNH", "academic.major_name"))
                        .child(self.academic_row("CHUYÊN NGÀNH", "academic.specialization"))
                        .child(self.academic_row("LOẠI HÌNH ĐÀO TẠO", "academic.type_of_training"))
                        .child(self.academic_row("CTĐT CỤ THỂ", "academic.training_program"))
                        .child(self.academic_row("LỚP SINH HOẠT", "academic.class_name"))
                        .child(self.academic_row(
                            "DIỆN TUYỂN SINH",
                            "academic.pre_university_program_check",
                        )),
                ),
            )
            .child(
                section_card(
                    Icon::Sparkles,
                    "Tiến độ học tập",
                    "Tổng hợp GPA, tín chỉ tích lũy và trạng thái học tập.",
                )
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .child(self.academic_row("GPA HIỆN TẠI", "academic.current_gpa"))
                        .child(
                            div()
                                .w_full()
                                .py(px(10.0))
                                .border_b_1()
                                .border_color(rgb(theme_colors().border))
                                .flex()
                                .items_center()
                                .gap(px(16.0))
                                .child(
                                    div()
                                        .w(px(210.0))
                                        .text_size(px(11.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(theme_colors().muted))
                                        .child("TÍN CHỈ TÍCH LŨY"),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .flex()
                                        .items_center()
                                        .gap(px(12.0))
                                        .child(
                                            div()
                                                .text_size(px(13.0))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .child(format!(
                                                    "{} / {}",
                                                    if passed_str.is_empty() { "0" } else { &passed_str },
                                                    if total_str.is_empty() { "0" } else { &total_str },
                                                )),
                                        )
                                        .child(
                                            div()
                                                .w(px(120.0))
                                                .h(px(6.0))
                                                .rounded(px(3.0))
                                                .bg(rgb(theme_colors().border))
                                                .child(
                                                    div()
                                                        .h_full()
                                                        .w(px(120.0 * (pct / 100.0)))
                                                        .rounded(px(3.0))
                                                        .bg(rgb(ACCENT_BLUE)),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(12.0))
                                                .text_color(rgb(theme_colors().muted))
                                                .child(format!("{pct:.1}%")),
                                        ),
                                ),
                        )
                        .child(self.academic_row("ĐÃ HỌC (HỌC KỲ)", "academic.learned_year"))
                        .child(self.academic_row(
                            "NĂM DỰ KIẾN TỐT NGHIỆP",
                            "academic.expected_graduation_year",
                        ))
                        .child(self.academic_row("NỢ HỌC PHÍ", "academic.tuition_debt"))
                        .child(
                            div()
                                .w_full()
                                .py(px(10.0))
                                .flex()
                                .items_center()
                                .gap(px(16.0))
                                .child(
                                    div()
                                        .w(px(210.0))
                                        .text_size(px(11.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(theme_colors().muted))
                                        .child("TRẠNG THÁI"),
                                )
                                .child(
                                    div()
                                        .px(px(10.0))
                                        .py(px(3.0))
                                        .rounded(px(999.0))
                                        .bg(rgba(0x065f4655))
                                        .border_1()
                                        .border_color(rgb(0x10b981))
                                        .text_size(px(12.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(SUCCESS_GREEN))
                                        .child(if status_text.is_empty() {
                                            "—".to_owned()
                                        } else {
                                            status_text
                                        }),
                                ),
                        ),
                ),
            )
            .into_any_element()
    }

    fn render_health_tab(&self) -> AnyElement {
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                section_card(
                    Icon::HeartPulse,
                    "Thông tin sức khỏe",
                    "Chỉ số sức khỏe và tiền sử bệnh lý (chế độ chỉ xem).",
                )
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .child(row_3(vec![
                            self.readonly_field("health.height_cm", "CHIỀU CAO (CM)", FieldBadge::Locked, false),
                            self.readonly_field("health.weight_kg", "CÂN NẶNG (KG)", FieldBadge::Locked, false),
                            self.readonly_field("health.blood_type", "NHÓM MÁU", FieldBadge::Locked, false),
                        ]))
                        .child(row_3(vec![
                            self.readonly_field("health.blood_pressure", "HUYẾT ÁP", FieldBadge::Locked, false),
                            self.readonly_field("health.vision", "THỊ LỰC", FieldBadge::Locked, false),
                            self.readonly_field(
                                "health.general_health_status",
                                "TÌNH TRẠNG SỨC KHỎE",
                                FieldBadge::Locked,
                                false,
                            ),
                        ]))
                        .child(row_3(vec![
                            self.readonly_field(
                                "health.mental_health_status",
                                "SỨC KHỎE TINH THẦN",
                                FieldBadge::Locked,
                                false,
                            ),
                            self.readonly_field(
                                "health.family_medical_history",
                                "TIỀN SỬ BỆNH GIA ĐÌNH",
                                FieldBadge::Locked,
                                false,
                            ),
                            self.readonly_field(
                                "health.personal_medical_history",
                                "TIỀN SỬ BỆNH CÁ NHÂN",
                                FieldBadge::Locked,
                                false,
                            ),
                        ]))
                        .child(row_3(vec![
                            self.readonly_checkbox_card("health.vaccinated", "Đã tiêm chủng", "Thông tin tiêm vắc xin."),
                            self.readonly_checkbox_card("health.heart_disease", "Bệnh tim mạch", "Tiền sử bệnh tim mạch."),
                            self.readonly_checkbox_card("health.neurological_disease", "Bệnh thần kinh", "Tiền sử bệnh thần kinh."),
                        ]))
                        .child(self.readonly_field(
                            "health.health_note",
                            "GHI CHÚ SỨC KHỎE",
                            FieldBadge::Locked,
                            true,
                        )),
                ),
            )
            .child(
                section_card(
                    Icon::Sparkles,
                    "Sở thích & Thể thao",
                    "Hoạt động văn nghệ, nhạc cụ và thể thao (chế độ chỉ xem).",
                )
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .child(row_2(vec![
                            self.readonly_checkbox_card("hobby.likes_music", "Yêu thích âm nhạc", "Tham gia hoặc yêu thích âm nhạc."),
                            self.readonly_checkbox_card("hobby.plays_instrument", "Chơi nhạc cụ", "Có khả năng chơi nhạc cụ."),
                        ]))
                        .child(row_3(vec![
                            self.readonly_field("hobby.instrument_name", "TÊN NHẠC CỤ", FieldBadge::Locked, false),
                            self.readonly_field("hobby.music_achievements", "THÀNH TÍCH ÂM NHẠC", FieldBadge::Locked, false),
                            self.readonly_field("hobby.sports_achievements", "THÀNH TÍCH THỂ THAO", FieldBadge::Locked, false),
                        ])),
                ),
            )
            .into_any_element()
    }

    fn render_scan_tab(&self) -> AnyElement {
        let items: Vec<ProfileScanItem> = self
            .profile
            .as_ref()
            .map(|p| p.image_profile.clone())
            .unwrap_or_default();

        let mut card = section_card(
            Icon::FileImage,
            "Hồ sơ scan",
            "Danh sách giấy tờ và ảnh hồ sơ đã nộp (chế độ chỉ xem, cập nhật trên website).",
        );

        if items.is_empty() {
            card = card.child(
                div()
                    .w_full()
                    .p(px(16.0))
                    .bg(rgb(theme_colors().input))
                    .border_1()
                    .border_color(rgb(theme_colors().border))
                    .rounded(px(8.0))
                    .text_size(px(13.0))
                    .text_color(rgb(theme_colors().muted))
                    .child(if self.loading {
                        "Đang tải danh sách hồ sơ scan…"
                    } else {
                        "Chưa có dữ liệu hồ sơ scan."
                    }),
            );
        } else {
            let mut grid = div().w_full().flex().flex_wrap().gap(px(12.0));
            for item in items {
                let is_valid = item.status.as_deref() == Some("valid");
                let badge_bg = if is_valid { 0x065f4655 } else { 0x1e293b88 };
                let badge_text = if is_valid { SUCCESS_GREEN } else { theme_colors().muted };
                let has_image = item.image_base64.is_some();

                grid = grid.child(
                    div()
                        .w(px(320.0))
                        .p(px(14.0))
                        .bg(rgb(theme_colors().input))
                        .border_1()
                        .border_color(rgb(theme_colors().border))
                        .rounded(px(10.0))
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .child(item.label),
                                )
                                .when_some(item.status_label, |this, label| {
                                    this.child(
                                        div()
                                            .px(px(8.0))
                                            .py(px(2.0))
                                            .rounded(px(999.0))
                                            .bg(rgba(badge_bg))
                                            .text_size(px(11.0))
                                            .text_color(rgb(badge_text))
                                            .child(label),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(rgb(theme_colors().muted))
                                .child(if has_image {
                                    "Đã nộp tệp đính kèm"
                                } else {
                                    "Chưa có tệp đính kèm"
                                }),
                        )
                        .when_some(item.locked_reason, |this, reason| {
                            this.child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(rgb(theme_colors().muted))
                                    .child(format!("🔒 {reason}")),
                            )
                        }),
                );
            }
            card = card.child(grid);
        }

        card.into_any_element()
    }

    fn render_insurance_tab(&self) -> AnyElement {
        section_card(
            Icon::ShieldCheck,
            "Bảo hiểm y tế (BHYT)",
            "Thông tin đăng ký khám chữa bệnh ban đầu và thẻ BHYT (chế độ chỉ xem).",
        )
        .child(row_3(vec![
            self.readonly_field(
                "health.registered_healthcare_facility",
                "CƠ SỞ KCB ĐĂNG KÝ",
                FieldBadge::Locked,
                false,
            ),
            self.readonly_field("bhyt.card_number", "SỐ THẺ BHYT", FieldBadge::Locked, false),
            self.readonly_field("bhyt.expiry_date", "HẠN SỬ DỤNG", FieldBadge::Locked, false),
        ]))
        .into_any_element()
    }

    fn render_rewards_tab(&self) -> AnyElement {
        let existing_rewards = self
            .profile
            .as_ref()
            .and_then(|p| p.rewards.as_ref())
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        let mut card = section_card(
            Icon::Award,
            "Khen thưởng",
            "Danh sách khen thưởng sinh viên (chế độ chỉ xem).",
        );

        if existing_rewards.is_empty() {
            card = card.child(
                div()
                    .p(px(14.0))
                    .bg(rgb(theme_colors().input))
                    .border_1()
                    .border_color(rgb(theme_colors().border))
                    .rounded(px(8.0))
                    .text_size(px(13.0))
                    .text_color(rgb(theme_colors().muted))
                    .child("Chưa có dữ liệu khen thưởng."),
            );
        } else {
            let mut list = div().w_full().flex().flex_col().gap(px(8.0));
            for item in existing_rewards {
                list = list.child(
                    div()
                        .p(px(10.0))
                        .bg(rgb(theme_colors().input))
                        .border_1()
                        .border_color(rgb(theme_colors().border))
                        .rounded(px(8.0))
                        .text_size(px(13.0))
                        .child(value_to_display(Some(&item)).unwrap_or_else(|| "—".to_owned())),
                );
            }
            card = card.child(list);
        }

        card.into_any_element()
    }

    fn render_account_tab(&self) -> AnyElement {
        section_card(
            Icon::CircleUserRound,
            "Tài khoản",
            "Thông tin tài khoản sinh viên trên cổng thông tin (chế độ chỉ xem).",
        )
        .child(row_3(vec![
            self.readonly_field("academic.student_code", "MÃ SINH VIÊN", FieldBadge::Locked, false),
            self.readonly_field("personal.school_email", "EMAIL TRƯỜNG", FieldBadge::Locked, false),
            self.readonly_field("personal.personal_email", "EMAIL CÁ NHÂN", FieldBadge::Locked, false),
        ]))
        .child(row_3(vec![
            self.readonly_field("personal.phone", "SỐ ĐIỆN THOẠI", FieldBadge::Locked, false),
            self.readonly_field("personal.fb_address", "FACEBOOK", FieldBadge::Locked, false),
            self.readonly_field("academic.enrollment_status", "TRẠNG THÁI", FieldBadge::Locked, false),
        ]))
        .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_address_card(
        &self,
        prefix: &str,
        title: &str,
        subtitle: &str,
        mode: AddressMode,
        required: bool,
        on_after: impl Fn(&gpui::MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
        on_before: impl Fn(&gpui::MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
    ) -> AnyElement {
        let suffix = match mode {
            AddressMode::AfterMerger => "new",
            AddressMode::BeforeMerger => "old",
        };
        let addr_key = format!("{prefix}_{suffix}");
        let star = if required { " *" } else { "" };
        let state_label = match mode {
            AddressMode::AfterMerger => format!("TỈNH / THÀNH PHỐ (MỚI){star}"),
            AddressMode::BeforeMerger => format!("TỈNH / THÀNH PHỐ (CŨ){star}"),
        };
        let ward_label = match mode {
            AddressMode::AfterMerger => format!("PHƯỜNG / XÃ (MỚI){star}"),
            AddressMode::BeforeMerger => format!("PHƯỜNG / XÃ (CŨ){star}"),
        };

        let mut cols = vec![
            self.readonly_field(
                &format!("{addr_key}.countryName"),
                &format!("QUỐC GIA{star}"),
                FieldBadge::None,
                false,
            ),
            self.readonly_field(&format!("{addr_key}.stateName"), &state_label, FieldBadge::None, false),
        ];
        if mode == AddressMode::BeforeMerger {
            cols.push(self.readonly_field(
                &format!("{addr_key}.districtName"),
                &format!("QUẬN / HUYỆN{star}"),
                FieldBadge::None,
                false,
            ));
        }
        cols.push(self.readonly_field(&format!("{addr_key}.wardName"), &ward_label, FieldBadge::None, false));

        section_card(Icon::House, title, subtitle)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .p(px(4.0))
                    .bg(rgb(theme_colors().input))
                    .border_1()
                    .border_color(rgb(theme_colors().border))
                    .rounded(px(9.0))
                    .child(address_mode_pill(
                        format!("{prefix}-addr-after"),
                        "Sau sáp nhập HC",
                        mode == AddressMode::AfterMerger,
                        on_after,
                    ))
                    .child(address_mode_pill(
                        format!("{prefix}-addr-before"),
                        "Trước sáp nhập HC",
                        mode == AddressMode::BeforeMerger,
                        on_before,
                    )),
            )
            .child(div().w_full().flex().flex_wrap().gap(px(12.0)).children(cols))
            .child(self.readonly_field(
                &format!("{addr_key}.street"),
                &format!("SỐ NHÀ / ĐƯỜNG{star}"),
                FieldBadge::None,
                false,
            ))
            .into_any_element()
    }

    fn readonly_field(
        &self,
        key: &str,
        label: &str,
        badge: FieldBadge,
        multiline: bool,
    ) -> AnyElement {
        let value = self.field_value(key);

        let badge_el = match badge {
            FieldBadge::Locked => div()
                .flex_shrink_0()
                .text_size(px(10.5))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(rgb(theme_colors().muted))
                .child("🔒 KHÓA")
                .into_any_element(),
            FieldBadge::None => div().into_any_element(),
        };

        let mut text_div = if value.is_empty() {
            div().text_color(rgb(theme_colors().muted)).child("—")
        } else {
            div().text_color(rgb(theme_colors().text)).child(value)
        };
        if !multiline {
            text_div = text_div
                .w_full()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis();
        }

        let mut box_el = div()
            .w_full()
            .overflow_hidden()
            .px(px(12.0))
            .py(px(9.0))
            .bg(rgb(theme_colors().input))
            .border_1()
            .border_color(rgb(theme_colors().border))
            .rounded(px(7.0))
            .text_size(px(13.0))
            .child(text_div);

        if multiline {
            box_el = box_el.min_h(px(68.0));
        } else {
            box_el = box_el.min_h(px(38.0)).flex().items_center();
        }

        div()
            .flex_1()
            .min_w(px(210.0))
            .overflow_hidden()
            .flex()
            .flex_col()
            .gap(px(5.0))
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(px(11.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(theme_colors().muted))
                            .child(label.to_owned()),
                    )
                    .child(badge_el),
            )
            .child(box_el)
            .into_any_element()
    }

    fn academic_row(&self, label: &str, key: &str) -> AnyElement {
        let value = self.field_value(key);
        div()
            .w_full()
            .py(px(10.0))
            .border_b_1()
            .border_color(rgb(theme_colors().border))
            .flex()
            .items_center()
            .gap(px(16.0))
            .child(
                div()
                    .w(px(210.0))
                    .text_size(px(11.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(theme_colors().muted))
                    .child(label.to_owned()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(px(13.0))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(if value.is_empty() {
                        rgb(theme_colors().muted)
                    } else {
                        rgb(theme_colors().text)
                    })
                    .child(if value.is_empty() {
                        "—".to_owned()
                    } else {
                        value
                    }),
            )
            .into_any_element()
    }

    fn readonly_checkbox_card(&self, key: &str, title: &str, subtitle: &str) -> AnyElement {
        let checked = self.bool_value(key);

        div()
            .flex_1()
            .min_w(px(210.0))
            .p(px(12.0))
            .bg(rgb(theme_colors().input))
            .border_1()
            .border_color(rgb(theme_colors().border))
            .rounded(px(8.0))
            .flex()
            .items_start()
            .gap(px(10.0))
            .child(
                div()
                    .mt(px(2.0))
                    .w(px(16.0))
                    .h(px(16.0))
                    .rounded(px(4.0))
                    .bg(rgb(if checked { 0x1e3a8a } else { 0x1e293b }))
                    .border_1()
                    .border_color(rgb(if checked { 0x3b82f6 } else { 0x334155 }))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(11.0))
                    .text_color(rgb(theme_colors().text))
                    .child(if checked { "✓" } else { "" }),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child(title.to_owned()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(rgb(theme_colors().muted))
                                    .child("🔒"),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(rgb(theme_colors().muted))
                            .child(subtitle.to_owned()),
                    ),
            )
            .into_any_element()
    }
}

fn section_card(icon: Icon, title: &str, subtitle: &str) -> gpui::Div {
    let icon_path = format!("lucide-icons/{}-active.svg", icon.name());
    div()
        .w_full()
        .p(px(20.0))
        .bg(rgba(crate::ui_config::surface_rgba(theme_colors().panel)))
        .border_1()
        .border_color(rgb(theme_colors().border))
        .rounded(px(12.0))
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(svg().path(icon_path).size(px(16.0)).text_color(rgb(ACCENT_BLUE)))
                        .child(
                            div()
                                .text_size(px(15.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(title.to_owned()),
                        ),
                )
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(rgb(theme_colors().muted))
                        .child(subtitle.to_owned()),
                ),
        )
}

fn address_mode_pill(
    id: String,
    label: &str,
    active: bool,
    on_click: impl Fn(&gpui::MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    div()
        .id(gpui::SharedString::from(id))
        .px(px(12.0))
        .py(px(6.0))
        .rounded(px(7.0))
        .bg(if active {
            rgb(theme_colors().border)
        } else {
            rgba(0x00000000)
        })
        .text_size(px(12.5))
        .font_weight(if active {
            gpui::FontWeight::SEMIBOLD
        } else {
            gpui::FontWeight::MEDIUM
        })
        .text_color(rgb(if active { theme_colors().text } else { theme_colors().muted }))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, on_click)
        .child(label.to_owned())
        .into_any_element()
}

fn row_3(children: Vec<AnyElement>) -> AnyElement {
    div()
        .w_full()
        .flex()
        .flex_wrap()
        .gap(px(14.0))
        .children(children)
        .into_any_element()
}

fn row_2(children: Vec<AnyElement>) -> AnyElement {
    div()
        .w_full()
        .flex()
        .flex_wrap()
        .gap(px(14.0))
        .children(children)
        .into_any_element()
}

fn spacer_col() -> AnyElement {
    div().flex_1().min_w(px(210.0)).into_any_element()
}

fn small_pill(text: &str) -> AnyElement {
    div()
        .px(px(7.0))
        .py(px(2.0))
        .rounded(px(5.0))
        .bg(rgb(theme_colors().border))
        .text_size(px(11.0))
        .text_color(rgb(theme_colors().muted))
        .child(text.to_owned())
        .into_any_element()
}

fn initials_of(name: &str) -> String {
    let parts: Vec<&str> = name.split_whitespace().collect();
    match parts.as_slice() {
        [] => "?".to_owned(),
        [only] => only.chars().take(2).collect::<String>().to_uppercase(),
        [first, .., last] => {
            let a = first.chars().next().unwrap_or_default();
            let b = last.chars().next().unwrap_or_default();
            format!("{a}{b}").to_uppercase()
        }
    }
}

fn format_date_string(raw: &str) -> String {
    let parts: Vec<&str> = raw.split('-').collect();
    if parts.len() == 3 && parts[0].len() == 4 {
        format!("{}/{}/{}", parts[2], parts[1], parts[0])
    } else {
        raw.to_owned()
    }
}

fn value_to_display(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::Null => None,
        Value::String(s) if s.is_empty() => None,
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(if *b { "Có" } else { "Không" }.to_owned()),
        other => serde_json::to_string(other).ok(),
    }
}

fn sync_address_fields(prefix: &str, value: Option<&Value>, fields: &mut HashMap<String, String>) {
    let Some(obj) = value.and_then(Value::as_object) else {
        return;
    };
    for key in [
        "countryName",
        "stateName",
        "districtName",
        "wardName",
        "street",
    ] {
        if let Some(text) = value_to_display(obj.get(key)) {
            fields.insert(format!("{prefix}.{key}"), text);
        }
    }
}

fn sync_parent_fields(
    prefix: &str,
    value: Option<&Value>,
    fields: &mut HashMap<String, String>,
    bool_fields: &mut HashMap<String, bool>,
) {
    let Some(obj) = value.and_then(Value::as_object) else {
        return;
    };
    if let Some(val) = obj.get("is_deceased_or_unknown").and_then(Value::as_bool) {
        bool_fields.insert(format!("{prefix}.is_deceased_or_unknown"), val);
    }
    for key in [
        "full_name",
        "phone",
        "email",
        "nationality",
        "ethnicity",
        "religion",
        "occupation",
        "eps_activities",
        "pre_30041975",
        "post_30041975",
    ] {
        if let Some(text) = value_to_display(obj.get(key)) {
            fields.insert(format!("{prefix}.{key}"), text);
        }
    }
}
