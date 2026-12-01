# Unreal và Black Myth: Wukong: khảo sát trên game thật

Ghi lại từ lần thử trên PC Windows ngày 29–30/11/2026 với bản Steam của Black Myth: Wukong, Expedition 33 và Lies of P.
Mọi con số dưới đây đọc ra bằng chính Studio (`core/src/engines/unreal/unreal_pak.rs`, test `real_pak`, `real_pak_dir`, `real_unreal`).
Khoá AES do người dùng nhập, không ghi trong repo.

## 1. Vì sao lúc đầu Studio không đọc được Wukong

Năm lớp chặn, gặp theo đúng thứ tự này:

| Lớp | Lúc đầu | Cách Studio xử lý bây giờ |
| --- | --- | --- |
| Chữ nằm trong gói `.pak`, không có file `.locres` rời | Studio chỉ đọc `.locres` người dùng đã giải nén sẵn | Tự đọc mục lục và nội dung `.pak` bản 4 tới 11 |
| Mục lục `.pak` mã hoá AES-256 | Không có khoá | Người dùng dán khoá của game vào ô "Khoá AES của game". Studio không dò, không bẻ khoá |
| Phần cuối file `.pak` của Wukong có thêm 2 byte sau số phiên bản | Đọc vị trí mục lục ra số rác, coi là "không phải pak chuẩn" | Tự dò: tìm số hiệu trong 512 byte cuối, thử số byte chèn thêm (0 tới 8) tới khi mục lục nằm gọn trong file |
| Phần đầu đứng trước dữ liệu mỗi file dài hơn chuẩn 1 byte | File mã hoá ra rác, file nén không giải được | Tự dò: với file nén, vị trí khối đầu trong bảng khối chính là độ dài thật của phần đầu; không có file nén thì dò theo số hiệu loại file (`.locres`, `.uasset`, `BKHD`, `RIFF`, PNG) |
| Dữ liệu nén Oodle | Chỉ đọc Zlib | Giải nén bằng `oozextract` (viết lại mã nguồn mở, MIT), không dùng thư viện của Epic |

Thêm hai điểm không phải định dạng nhưng cũng làm hỏng kết quả:

- Bản chữ mới nhất nằm trong gói vá `pakchunk26-Windows_P.pak`, không nằm trong gói chính. Studio giờ duyệt gói theo đúng thứ tự ưu tiên của Unreal (gói `_P` trước, rồi tên xếp sau).
- Thư mục game có một `Content/Paks` khác của công cụ báo lỗi (`Engine/Programs/CrashReportClient`). Lần cài thử đầu, gói mod bị ghi nhầm vào đó. Studio giờ bỏ qua mọi gói dưới `Engine/`.

Hai điểm lệch của Wukong được biết nhờ đọc cách FModel (thư viện CUE4Parse, Apache 2.0) xử lý game này; Studio viết lại cách dò tổng quát, không chép mã.

Kết quả tự dò trên gói thật: Wukong ra (cuối file +2, phần đầu +1); Expedition 33 và gói do Studio ghi ra (0, 0).

## 2. Chữ

| Game | Gói | Nén | Mã hoá | File chữ | Số câu |
| --- | --- | --- | --- | --- | --- |
| Black Myth: Wukong | bản 11, biến thể riêng | Oodle | mục lục và `.uasset` | `b1/Content/Localization/Game/en/Game.locres` (gói `pakchunk26-Windows_P.pak`, bản cũ hơn trong `pakchunk16`) | 8.900 |
| Expedition 33 | bản 11 chuẩn | Oodle | không | `Sandfall/Content/Localization/Game/en-US/Game.locres` | 12.321 |
| Lies of P | bản 11 | Zlib | mục lục | chưa đọc được: chưa có khoá | |

Wukong có sẵn `Localization/Game/vi/Game.locres` nhưng rỗng (37 byte): chưa có tiếng Việt chính thức.

Khoá của mỗi chuỗi trong `.locres` của Wukong có dạng `StringKVMapDesc/<Bảng>.<mã>.<trường>`, ví dụ
`StringKVMapDesc/FUStDialogueDesc.101010001.Content` = "On the go, bent the toe,". 4.245 trong 8.900 câu là lời thoại
(`FUStDialogueDesc`), còn lại là vật phẩm, giao diện, thành tựu...

Bảng lời thoại gốc là protobuf: `b1/Content/00Main/PBTable/NoneRuntime/FUStDialogueDesc-Main.data` (và `-Battle`, `-Bajie`),
mỗi bản ghi: trường 1 = mã câu, trường 2 = tên người nói (tiếng Trung, vd. 狼妖甲, 土地公), trường 3 = câu tiếng Trung.
Thứ tự bản ghi là thứ tự trong game: 259 mã đầu của `-Main` là đoạn mở đầu chương 1.

Bản Việt hoá: một gói `b1/Content/Paks/~mods/zz_GentransVietHoa_P.pak` (bản 11 chuẩn, không nén, không mã hoá) chứa lại
`Game.locres` tiếng Anh đã thay chữ. **Chưa xác nhận game nạp gói này** (cần chạy game bằng tài khoản có game).

## 3. Tiếng (Wwise)

Wwise SoundBank bản 145 (0x91, Wwise 2022.1). Tất cả dưới `b1/Content/00Main/Audio/SoundBank/`:

| Thư mục | `pakchunk10` | `pakchunk0` | `pakchunk26_P` | Ý nghĩa |
| --- | --- | --- | --- | --- |
| `Media/<NN>/<id>.wem` | 34.662 | 1.986 | | âm thanh không theo ngôn ngữ |
| `Event/<NN>/<tên>.bnk` | 15.212 | 1.388 | | mỗi sự kiện một file nhỏ |
| `Media/English(US)/<NN>/<id>.wem` | 2.946 | 240 | 49 | tiếng thoại tiếng Anh |
| `Event/English(US)/<NN>/<tên>.bnk` | 2.183 | 114 | 23 | sự kiện thoại tiếng Anh |
| `Media/Chinese/...`, `Event/Chinese/...` | 3.076 / 2.183 | 245 / 114 | 2 / 0 | bản tiếng Trung |

- `<NN>` của `.wem` là hai chữ số đầu của id (vd. `Media/English(US)/10/1000116486.wem`).
- Tên sự kiện mô tả nhân vật và thứ tự, không chứa mã câu: `EVT_enm_hfs_yuanshoucheng_voice_dialogue_001.bnk`,
  `EVT_enm_mgd_yangjian_01_dialogue_049.bnk`, `EVT_voice_seq_hfs_quest_jiuhou.bnk`, `DIA_GYCY_...`.
- Codec của 40 file `.wem` tiếng Anh lấy mẫu: 27 Vorbis (thẻ 0xFFFF), 13 PTADPCM (thẻ 0x8311); đều một kênh trừ 3 file 12 kênh.
  Cỡ từ 10 KB tới 5 MB, trung bình khoảng 300 KB.
- Trong file `.bnk` của sự kiện, object Sound (loại 0x02 trong khối HIRC) ghi: id plugin codec (4 byte, `01 00 04 00` =
  Vorbis; PCM là `01 00 01 00`), kiểu stream, id file `.wem` nguồn (4 byte), cỡ media (4 byte).

Nghĩa là thay một câu thoại = ghi một file `.wem` mới cùng id, và nếu đổi codec thì sửa id plugin và cỡ media trong `.bnk`
của sự kiện đó; cả hai đặt vào gói mod. Studio có thể tự ghi `.wem` dạng PCM, không cần công cụ Wwise của Audiokinetic
(công cụ đó không được đóng kèm). **Chưa viết và chưa thử trong game.**

### Chỗ còn thiếu: nối câu thoại với sự kiện tiếng

Chưa tìm ra bảng nào nối mã câu (`FUStDialogueDesc.<mã>`) với tên sự kiện hay id `.wem`. Bảng lời thoại không có trường đó.
Các bảng chưa mở: `FUStAudioExtendDesc`, `FUStMovieSequenceDesc`, `FUStSeqAudioJumpLengthDesc`, và các asset Level Sequence.
Hướng dự phòng không phụ thuộc game: giải mã `.wem` tiếng Anh, chuyển thành chữ rồi so với câu tiếng Anh trong `.locres`.

## 4. Chưa kiểm chứng

- Game thật nạp gói mod bản 11 chuẩn do Studio ghi (Wukong dùng biến thể riêng cho gói gốc; cộng đồng vẫn dùng gói chuẩn làm mod).
- Font của Wukong có đủ dấu tiếng Việt hay không.
- `.wem` rời trong gói `~mods` có đè được file gốc không.
- Giải mã AES trên một game chuẩn có khoá (Lies of P).

## 5. Cập nhật 30/11/2026: thử trong game

Đã xác nhận trong game (người dùng xem): **bản Việt hoá hiện trong Black Myth: Wukong**, sau khi qua thêm hai lớp chặn nữa.

| Lớp | Hiện tượng | Cách xử lý |
| --- | --- | --- |
| Game ký từng gói `.pak` (file `.sig` cùng tên) | Gói mod cài đúng chỗ nhưng game bỏ qua, chữ vẫn tiếng Anh, không báo lỗi gì trong log | Mở game với tham số `-fileopenlog` (cách của cộng đồng mod). Studio nhận biết game ký gói (`locres::signed_paks`) và ghi hướng dẫn vào ghi chú dự án. Cách còn lại của cộng đồng là DLL bỏ kiểm tra chữ ký (UE4SS); Studio không dùng |
| Gói mod ghi theo chuẩn Unreal trong khi game dùng biến thể riêng | Chưa tách được ảnh hưởng riêng của lớp này | Studio ghi gói mod theo đúng biến thể của gói game (`unreal_pak::write_like`). Bản đã chạy được trong game là bản ghi theo biến thể, mở với `-fileopenlog`; chưa thử gói chuẩn cùng tham số đó |

Bài học về cách kiểm chứng: "game không giữ file gói mod đang mở" không chứng minh được game không nạp gói, vì game cũng không giữ nhiều gói chính thức của nó. Chỉ có nhìn trong game mới chắc.

Tiếng:

- Tiếng thoại trong trận của Nhị Lang Thần (`EVT_enm_mgd_yangjian_01_dialogue_NNN`, 63 sự kiện) là PTADPCM (thẻ 0x8311), không phải Vorbis.
  Studio có bộ giải mã (`wwise::ptadpcm_decode`, viết lại theo vgmstream). 63 đoạn nghe ra chữ, 62 đoạn ghép được với câu thoại, 62 đoạn có tiếng Việt.
- Bản lồng tiếng Anh trên máy thử không đủ: nhiều sự kiện tiếng Anh trỏ về file tiếng Trung (Thổ Địa: 24/61 có tiếng Anh).
  Studio nghe cả tiếng Trung, so với bản chữ tiếng Trung của game (`locres::culture_texts`) rồi suy ra câu cần đọc, và thay `.bnk` của mọi ngôn ngữ.
- Lời thoại của đoạn phim mở đầu (mã câu `100010xxx`) mới dịch chữ; tiếng của phim chưa xem tới.
- **Chưa xác nhận**: game phát được `.wem` PCM do Studio ghi kèm `.bnk` đã sửa.
