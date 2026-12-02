# SamSoundCard

**โปรแกรมกด Sound effect ฟรีสำหรับ Windows** — กดปุ่มบนคีย์บอร์ดแล้วเล่นเสียง
ทำมาเพื่อ VJ / สตรีมเมอร์ TikTok Live, ดีเจ, งานอีเวนต์ และละครเวที

**A free keyboard sampler / soundboard for Windows** — press a key, play a sound.
Made for TikTok Live VJs and streamers, DJs, events and theatre.

[ภาษาไทย](#ภาษาไทย) · [English](#english)

> SamSoundCard by chawasam — https://github.com/chawasam/samsoundcard · TikTok [@samsoundcard](https://www.tiktok.com/@samsoundcard) · LINE [@samsoundcard](https://line.me/R/ti/p/@samsoundcard)

---

## ภาษาไทย

### ดาวน์โหลด

1. ไปที่หน้า [**Releases**](https://github.com/chawasam/samsoundcard/releases/latest) แล้วกดไฟล์ **`SamSoundCard-setup.exe`**
2. เปิดไฟล์ที่โหลดมา → ติดตั้ง (ไม่ต้องใช้สิทธิ์ Admin, ติดตั้งเฉพาะผู้ใช้คนนั้น)
3. ต้องการ Windows 10 หรือ 11 แบบ 64-bit

### Windows เด้งเตือนว่า "โปรแกรมที่ไม่รู้จัก" — ต้องกดยังไง

SamSoundCard ยังไม่ได้ซื้อใบรับรองผู้พัฒนา (ราคาหลักหมื่นต่อปี) Windows เลยไม่รู้จักชื่อผู้พัฒนาและเตือนไว้ก่อน
ไม่ได้แปลว่าไฟล์มีไวรัส ซอร์สโค้ดทั้งหมดเปิดให้ดูได้ใน repo นี้

**กล่องสีน้ำเงิน/ขาว "Windows protected your PC"** (เจอบ่อยสุด)
1. กด **More info** (ตัวหนังสือเล็กๆ ใต้ข้อความ)
2. กดปุ่ม **Run anyway** ที่โผล่ขึ้นมา
3. ติดตั้งตามขั้นตอนปกติ

**กล่องสีดำ "Smart App Control blocked an app"** (Windows 11 บางเครื่อง)
กล่องนี้ไม่มีปุ่ม Run anyway — ต้องปิด Smart App Control ก่อนติดตั้ง:
Settings → Privacy & security → Windows Security → App & browser control → Smart App Control settings → **Off**
แล้วรันไฟล์ติดตั้งอีกครั้ง
⚠️ เปิดกลับได้เฉพาะเครื่องที่ OS build ตั้งแต่ 26100.8116 (24H2) / 26200.8116 (25H2) ขึ้นไป — ต่ำกว่านั้นปิดแล้วเปิดคืนไม่ได้
(ดูที่ Settings → System → About) ไม่อยากปิดก็ใช้เครื่องอื่นได้

**เบราว์เซอร์เตือนตอนดาวน์โหลด** (Edge/Chrome: "ไม่ค่อยมีคนดาวน์โหลด") → กด **⋯** → **Keep** / **เก็บไว้**

### ใช้งานเบื้องต้น

- **ใส่เสียง:** ลากไฟล์เสียงจาก Explorer มาวางบนปุ่ม หรือดับเบิลคลิกปุ่มว่าง
- **เล่นเสียง:** กดปุ่มบนคีย์บอร์ด (หรือคลิกปุ่มบนจอ) · **Esc** หรือ **Backspace** = หยุดเสียงทั้งหมด
- **ปรับแต่งปุ่ม:** คลิกปุ่ม แล้วปรับที่คอลัมน์ขวา · คลิกขวา = เมนูลัด
- **กดตอนอยู่ในโปรแกรมอื่น (เช่น ระหว่างไลฟ์):** เปิด **รับคีย์เบื้องหลัง** ที่แถบด้านบน
  - ถ้าโปรแกรมไลฟ์ทำงานแบบ Administrator (เช่น TikTok LIVE Studio) Windows จะไม่ส่งคีย์มาให้ —
    SamSoundCard จะเตือนเอง ให้กด **เปิดใหม่แบบ Admin**
- **เจอปัญหา:** กดปุ่ม **📋 คัดลอก log** ที่แถบล่าง แล้ววางส่งในแชท LINE @samsoundcard

### ความสามารถ

- คีย์บอร์ดเต็ม (รวมแป้นตัวเลข/ปุ่มนำทาง) หรือมุมมองแพด · หลายแบงก์ (Ctrl+PgUp / Ctrl+PgDn สลับ)
- โหมดเล่น 5 แบบ: เล่นซ้อน · หยุด-เล่นใหม่ · กดซ้ำ=หยุด · เล่นวน · กดค้าง และโหมดปุ่มละเอียดแบบ Soundplant 10 แบบ (+ โหมดตอนกด Shift)
- ลำดับความสำคัญ (Normal / High / Highest / Autokill / Autofade / Duck), กลุ่มตัดเสียง (choke), เล่นได้ครั้งเดียว
- Playlist ต่อปุ่ม: เล่นต่อกัน / พร้อมกัน / ทีละเพลง, วน, สุ่ม
- ตัดหัวท้ายเสียงบนกราฟคลื่นเสียง, ส่งออกช่วงที่เลือกเป็น WAV
- ระดับเสียง, ความเร็ว/คีย์, แพน, สุ่มคีย์/ความดัง, low-pass / high-pass, fade in/out
- ปรับความดังอัตโนมัติ (LUFS) ให้ทุกเสียงดังเท่ากัน, limiter กันเสียงแตก
- อัดเสียงจากไมค์ลงปุ่ม, อัดเสียงที่โปรแกรมเล่นออกเป็นไฟล์ WAV
- MIDI: ผูกโน้ตกับปุ่ม, ผูกลูกบิด/เฟดเดอร์ (CC) กับระดับเสียง แพน ความเร็ว fade และเสียงหลัก
- เปิดไฟล์ wav, mp3, flac, ogg, m4a, aac, aiff และเสียงจากไฟล์วิดีโอ mp4, mov, mkv, webm
- นำเข้า keymap ของ Soundplant (ไฟล์จาก Soundplant 50 ขึ้นไป), บันทึก keymap พร้อมรวมไฟล์เสียงไว้โฟลเดอร์เดียว
- เลือกอุปกรณ์เสียงออก, ธีมสี, ขนาดตัวอักษร, ภาษาไทย/อังกฤษ, ย่อไปถาด (tray)

### Build จากซอร์สโค้ด

ต้องมี [Rust](https://rustup.rs) (stable) และ [Node.js](https://nodejs.org) 20 ขึ้นไป

```bash
npm install
npm --prefix ui install
npm run build          # ไฟล์ติดตั้งอยู่ที่ target/release/bundle/nsis/
npm run dev            # โหมดพัฒนา
cargo test -p engine   # ทดสอบ audio engine
```

### สัญญาอนุญาต (สรุป — ฉบับเต็มดู [LICENSE](LICENSE))

- ✅ ใช้ฟรีได้ทุกงาน รวมถึงไลฟ์หารายได้ งานจ้าง ร้านค้า
- ✅ แก้ไขโค้ดได้ และแจกต่อได้ทั้งต้นฉบับและฉบับแก้ไข
- ❌ **ห้ามขาย** หรือเก็บเงินค่าโปรแกรม/ฉบับแก้ไขในทุกรูปแบบ — แจกต่อต้องฟรี
- 📝 **แจกต่อต้องให้เครดิตทุกครั้ง:** `SamSoundCard by chawasam — https://github.com/chawasam/samsoundcard · TikTok @samsoundcard` และแนบไฟล์ LICENSE
- ✏️ ฉบับแก้ไขต้องบอกว่าแก้ไข และห้ามอ้างว่าเป็นฉบับทางการ

หมายเหตุ: สัญญาแบบ "ห้ามขาย" ไม่นับเป็น open source ตามนิยามของ OSI — เป็นแบบ "เปิดซอร์สให้ใช้ฟรี" (source-available)

SamSoundCard ไม่มีส่วนเกี่ยวข้องกับ Soundplant หรือ TikTok — ชื่อเหล่านั้นใช้เพื่ออธิบายความเข้ากันได้เท่านั้น

---

## English

### Download

1. Open [**Releases**](https://github.com/chawasam/samsoundcard/releases/latest) and download **`SamSoundCard-setup.exe`**
2. Run it and install (per-user, no Administrator rights needed)
3. Requires Windows 10 or 11, 64-bit

### "Windows protected your PC" / unknown publisher warning

SamSoundCard is not signed with a paid code-signing certificate, so Windows does not recognise the
publisher yet. That does not mean the file is unsafe — the full source code is in this repository.

**Blue/white "Windows protected your PC" (SmartScreen)** — most common
1. Click **More info** (the small text under the message)
2. Click **Run anyway**
3. Install as usual

**Black "Smart App Control blocked an app"** (some Windows 11 PCs)
This dialog has no Run anyway button; Smart App Control has to be turned off before installing:
Settings → Privacy & security → Windows Security → App & browser control → Smart App Control settings → **Off**,
then run the installer again.
⚠️ It can be switched back on only from OS build 26100.8116 (24H2) / 26200.8116 (25H2); on older builds
turning it off cannot be undone without resetting Windows (check Settings → System → About).

**Browser download warning** (Edge/Chrome: "not commonly downloaded") → **⋯** → **Keep**

### Quick start

- **Add a sound:** drag audio files from Explorer onto a key, or double-click an empty key
- **Play:** press the key (or click it) · **Esc** or **Backspace** stops everything
- **Edit a key:** click it and use the right-hand panel · right-click for the quick menu
- **Trigger while another app has focus (e.g. during a live):** turn on **Background keys** in the top bar
  - If your live app runs as Administrator (e.g. TikTok LIVE Studio), Windows withholds its keys —
    SamSoundCard warns you and offers **Restart as Administrator**
- **Having a problem?** Click **📋 Copy log** in the bottom bar and paste it in the LINE chat @samsoundcard

### Features

- Full keyboard (incl. numpad / navigation block) or pad view · multiple banks (Ctrl+PgUp / Ctrl+PgDn)
- 5 simple play modes (layer · restart · toggle · loop · hold) plus the 10 Soundplant-style keymodes (and a Shift keymode)
- Priorities (Normal / High / Highest / Autokill / Autofade / Duck), choke groups, play-once keys
- Per-key playlists: sequential / simultaneous / step, loop, shuffle
- Waveform trim with numeric start/end, export the selection as WAV
- Volume, speed/pitch, pan, random pitch/gain, low-pass / high-pass, fade in/out
- Automatic loudness matching (LUFS) and an output limiter
- Record from a microphone onto a key; record the program output to WAV
- MIDI: map notes to keys; knobs/faders (CC) for volume, pan, speed, fades and master volume
- Plays wav, mp3, flac, ogg, m4a, aac, aiff and the audio track of mp4, mov, mkv, webm
- Soundplant keymap import (files from Soundplant 50 or newer); save a keymap together with all its sounds in one folder
- Output device selection, colour themes, text size, Thai/English UI, minimize to tray

### Build from source

Requires [Rust](https://rustup.rs) (stable) and [Node.js](https://nodejs.org) 20+.

```bash
npm install
npm --prefix ui install
npm run build          # installer in target/release/bundle/nsis/
npm run dev            # development mode
cargo test -p engine   # audio engine tests
```

### License (summary — the full text is in [LICENSE](LICENSE))

- ✅ Free to use for anything, including monetised live streams, paid gigs and businesses
- ✅ You may modify it and redistribute the original or your modified version
- ❌ **No selling** — you may not charge for the program or a modified version in any way; every copy must be free
- 📝 **Credit every time you redistribute:** `SamSoundCard by chawasam — https://github.com/chawasam/samsoundcard · TikTok @samsoundcard`, plus the LICENSE file
- ✏️ Modified versions must say they are modified and must not claim to be the official one

Note: because of the no-selling clause this is *source-available*, not "open source" by the OSI definition.

SamSoundCard is not affiliated with Soundplant or TikTok; those names are used only to describe compatibility.
