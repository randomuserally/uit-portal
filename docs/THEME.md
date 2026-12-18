# Hướng dẫn tùy chỉnh theme (tệp JSON)

UITClient cho phép đổi màu, phông chữ, bo góc và độ đục của giao diện bằng một tệp JSON.
Tệp này có thể nhập vào, xuất ra và chia sẻ cho người khác ngay trong **Cài đặt → Giao diện → Nhập / xuất theme**.

## 1. Quy trình nhanh

1. Mở **Cài đặt → Giao diện** và bật **chế độ thử nghiệm** (theme chỉ có hiệu lực khi bật).
2. Nhấn **Tải tệp mẫu** để lưu một tệp theme (mặc định là theme "UIT Dark").
3. Mở tệp bằng trình soạn thảo văn bản (VS Code, TextEdit ở chế độ văn bản thuần, Notepad…) và sửa giá trị.
4. Nhấn **Nhập theme...** và chọn tệp vừa sửa. Theme được áp dụng và lưu ngay.
5. Muốn chia sẻ theme đang dùng: nhấn **Xuất theme...**.

## 2. Tệp mẫu

```json
{
  "primary_accent": "#0a627d",
  "app_background": "#0c1322",
  "surface_background": "#0f1420",
  "border_color": "#1e293b",
  "text_primary": "#e4f0f4",
  "text_secondary": "#94a3b8",
  "font_family": "Be Vietnam Pro",
  "border_radius": 12.0,
  "surface_opacity": 1.0
}
```

## 3. Ý nghĩa từng trường

| Trường | Kiểu | Ảnh hưởng tới |
|---|---|---|
| `primary_accent` | màu | Màu nhấn: nút chính, mục đang chọn, dòng nổi bật. |
| `app_background` | màu | Nền toàn ứng dụng, ô nhập liệu, thanh tiêu đề. |
| `surface_background` | màu | Nền các thẻ và bảng (Dashboard, Hồ sơ, Thời khóa biểu, Bảng điểm, Điểm rèn luyện, Lịch thi, Học phí…). |
| `border_color` | màu | Viền thẻ, đường kẻ bảng, nền mục đang chọn. |
| `text_primary` | màu | Chữ chính, số liệu, tiêu đề. |
| `text_secondary` | màu | Chữ phụ, nhãn, mô tả. |
| `font_family` | chuỗi | Tên phông chữ. Phải là phông đã cài trên máy. Gợi ý: `Be Vietnam Pro`, `Segoe UI`, `Arial`, `Tahoma`, `Georgia`, `Consolas`. |
| `border_radius` | số | Bo góc, từ `0` đến `32`. |
| `surface_opacity` | số | Độ đục của thẻ, từ `0.15` (gần trong suốt) đến `1.0` (đặc). |

### Định dạng màu

- Chuỗi hex 6 ký tự có dấu `#`, ví dụ `"#2563eb"`. Dấu `#` có thể bỏ, nhưng nên giữ.
- Không dùng tên màu (`"red"`), mã 3 ký tự (`"#fff"`) hay mã có kênh alpha (`"#rrggbbaa"`): những giá trị này bị từ chối. Muốn thẻ trong suốt, dùng `surface_opacity`.
- Số nguyên cũng được chấp nhận (ví dụ `2450411`), nhưng chuỗi hex dễ đọc hơn.

## 4. Quy tắc khi nhập tệp

- **Trường thiếu** lấy giá trị mặc định ở bảng trên, nên có thể chỉ ghi vài trường: `{"primary_accent": "#e11d48"}`.
- **Trường lạ** bị bỏ qua.
- **Giá trị số vượt giới hạn** bị cắt về giới hạn (ví dụ `border_radius: 999` thành `32`). `font_family` để trống thì dùng `Be Vietnam Pro`.
- Tệp có thể là khối theme như trên, hoặc cả tệp `ui_config.json` (app lấy trường `theme` bên trong).
- Tệp **bị từ chối kèm hộp thoại lỗi, không đổi gì** khi: không phải JSON hợp lệ; không có trường theme nào; một màu sai định dạng; một giá trị sai kiểu (ví dụ `border_radius` là chữ).
- JSON không cho phép chú thích (`//`) và dấu phẩy thừa ở cuối.

## 5. Độ tương phản

Giữ chữ chính (`text_primary`) tương phản đủ với `app_background` và `surface_background` (tỷ lệ từ khoảng 3:1 trở lên, càng cao càng dễ đọc). Nếu thấp hơn 3:1, Cài đặt sẽ hiện cảnh báo. Nền sáng đi với chữ tối, nền tối đi với chữ sáng.

Một số màu **không** đổi theo theme vì mang ý nghĩa riêng: đỏ cho lỗi, xanh lá/vàng/đỏ cho trạng thái (trên nền sáng, app tự dùng bản đậm hơn của các màu trạng thái trong tab Lịch thi, Học phí…), và màu icon của từng ô thống kê.

## 6. Ví dụ

**Giao diện sáng**
```json
{
  "primary_accent": "#0284c7",
  "app_background": "#f1f5f9",
  "surface_background": "#ffffff",
  "border_color": "#cbd5e1",
  "text_primary": "#0f172a",
  "text_secondary": "#475569"
}
```

**Tím đêm, thẻ hơi trong suốt, bo góc lớn**
```json
{
  "primary_accent": "#7c3aed",
  "app_background": "#110c1f",
  "surface_background": "#1a1330",
  "border_color": "#322558",
  "text_primary": "#f3e8ff",
  "text_secondary": "#c4b5fd",
  "border_radius": 20,
  "surface_opacity": 0.85
}
```

### Các bộ màu có sẵn (presets)

| Tên | primary_accent | app_background | surface_background | border_color | text_primary | text_secondary |
|---|---|---|---|---|---|---|
| UIT Dark | #0a627d | #0c1322 | #0f1420 | #1e293b | #e4f0f4 | #94a3b8 |
| Ocean Blue | #2563eb | #0a1020 | #111b33 | #223254 | #f1f5f9 | #93c5fd |
| Midnight Violet | #7c3aed | #110c1f | #1a1330 | #322558 | #f3e8ff | #c4b5fd |
| Emerald Slate | #059669 | #081714 | #0e231f | #1b3e37 | #ecfdf5 | #6ee7b7 |
| Rose Dusk | #e11d48 | #190d14 | #26141f | #472338 | #ffe4e6 | #fda4af |
| Warm Light | #0284c7 | #f1f5f9 | #ffffff | #cbd5e1 | #0f172a | #475569 |

## 7. Vị trí tệp cấu hình và đặt lại

Theme đang dùng được lưu trong `ui_config.json`, trường `theme`:

- macOS / Linux: `~/.config/UITClient/ui_config.json` (hoặc `$XDG_CONFIG_HOME/UITClient/`)
- Windows: `%APPDATA%\UITClient\ui_config.json`

Có thể sửa trực tiếp tệp này khi app đang **tắt**. Muốn quay về theme gốc: chọn preset **UIT Dark**, hoặc nhập lại tệp mẫu, hoặc xóa khối `theme` trong `ui_config.json`.

## 8. Xử lý lỗi thường gặp

| Hiện tượng | Nguyên nhân thường gặp |
|---|---|
| "the file is not valid JSON" | Thiếu/dư dấu phẩy, thiếu dấu ngoặc kép, có chú thích `//`. Dán nội dung vào một trình kiểm tra JSON để tìm chỗ sai. |
| "no theme fields found" | Tệp không chứa trường nào của theme (sai tên trường, ví dụ `accent` thay vì `primary_accent`). |
| "invalid hex color" | Màu không phải dạng `#rrggbb`. |
| Nhập xong nhưng giao diện không đổi | Chế độ thử nghiệm đang tắt. |
| Phông chữ không đổi | Phông chưa được cài trên máy; app dùng phông thay thế. |
