use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Tab {
    // tổng quan
    ThongBao,
    #[default]
    TrangChu,
    HoSoCaNhan,
    // học vụ
    ThoiKhoaBieu,
    BangDiem,
    DiemRenLuyen,
    KhoaLuanTotNghiep,
    DangKyXetTotNghiep,
    LichThi,
    LichCoiThi,
    LichSinhHoat,
    PhieuKhaoSat,
    // thi cử
    HoanThiVaThiLai,
    PhucKhaoDiem,
    // giấy tờ
    GiayXacNhan,
    XacNhanChungChi,
    DangKyBangDiem,
    // tài chính
    HocPhi,
    GiaHanHocPhi,
    HocBong,
    // cuộc sống
    DangKyGuiXe,
    DangKyNgoaiTru,
    DangKyKhamSucKhoe,
    BangThong,
    TrangCuaToi,
    CaiDat,
}

impl Tab {
    pub fn label(&self) -> &'static str {
        match self {
            Self::ThongBao => "Thông báo",
            Self::TrangChu => "Trang chủ",
            Self::HoSoCaNhan => "Hồ sơ cá nhân",
            Self::ThoiKhoaBieu => "Thời khóa biểu",
            Self::BangDiem => "Bảng điểm",
            Self::DiemRenLuyen => "Điểm rèn luyện",
            Self::KhoaLuanTotNghiep => "Khóa luận tốt nghiệp",
            Self::DangKyXetTotNghiep => "Đăng ký xét tốt nghiệp",
            Self::LichThi => "Lịch thi",
            Self::LichCoiThi => "Lịch coi thi",
            Self::LichSinhHoat => "Lịch sinh hoạt",
            Self::PhieuKhaoSat => "Phiếu khảo sát",
            Self::HoanThiVaThiLai => "Hoãn thi & Thi lại",
            Self::PhucKhaoDiem => "Phúc khảo điểm",
            Self::GiayXacNhan => "Giấy xác nhận",
            Self::XacNhanChungChi => "Xác nhận chứng chỉ",
            Self::DangKyBangDiem => "Đăng ký Bảng điểm",
            Self::HocPhi => "Học phí",
            Self::GiaHanHocPhi => "Gia hạn học phí",
            Self::HocBong => "Học bổng",
            Self::DangKyGuiXe => "Đăng ký gửi xe",
            Self::DangKyNgoaiTru => "Đăng ký ngoại trú & tạm trú",
            Self::DangKyKhamSucKhoe => "Đăng ký khám sức khỏe",
            Self::BangThong => "Băng thông",
            Self::TrangCuaToi => "Trang của tôi",
            Self::CaiDat => "Cài đặt",
        }
    }
}

pub const SECTIONS: &[(&str, &[Tab])] = &[
    ("TỔNG QUAN", &[Tab::ThongBao, Tab::TrangChu, Tab::HoSoCaNhan]),
    (
        "HỌC VỤ",
        &[
            Tab::ThoiKhoaBieu,
            Tab::BangDiem,
            Tab::DiemRenLuyen,
            Tab::KhoaLuanTotNghiep,
            Tab::DangKyXetTotNghiep,
            Tab::LichThi,
            Tab::LichCoiThi,
            Tab::LichSinhHoat,
            Tab::PhieuKhaoSat,
        ],
    ),
    ("THI CỬ", &[Tab::HoanThiVaThiLai, Tab::PhucKhaoDiem]),
    (
        "GIẤY TỜ",
        &[Tab::GiayXacNhan, Tab::XacNhanChungChi, Tab::DangKyBangDiem],
    ),
    ("TÀI CHÍNH", &[Tab::HocPhi, Tab::GiaHanHocPhi, Tab::HocBong]),
    (
        "CUỘC SỐNG",
        &[
            Tab::DangKyGuiXe,
            Tab::DangKyNgoaiTru,
            Tab::DangKyKhamSucKhoe,
            Tab::BangThong,
        ],
    ),
];
