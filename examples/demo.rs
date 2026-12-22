//! Natočí ukázkové video: skutečné UI se vykresluje mimo obrazovku do scény
//! s plochou Windows, vstupy se posílají přímo oknu a snímky dostává FFmpeg.
//!
//! cargo run --release --example demo -- <cesta k ffmpeg> <výstup.mp4>

use std::cell::{Cell, RefCell};
use std::error::Error;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::time::Duration;

use listecky::{App, Note, create_app};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Key, Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{
    ComponentHandle, Image, LogicalPosition, Model, PhysicalSize, Rgb8Pixel, Rgba8Pixel,
    SharedPixelBuffer, SharedString,
};

const FPS: u32 = 30;
const SCALE: f32 = 1.25;
const WIDTH: u32 = 1920;
const HEIGHT: u32 = 1080;
const APP_WIDTH: u32 = 1250;
const APP_HEIGHT: u32 = 850;
/// Levý horní roh obsahu okna aplikace na ploše.
const ORIGIN: (f32, f32) = (268.0, 80.0);
const CURSOR_SIZE: u32 = 48;

slint::slint! {
    #[edition = "1.19"]
    component Glyph inherits Text {
        color: white;
        font-family: "Segoe Fluent Icons";
        horizontal-alignment: center;
        vertical-alignment: center;
    }

    component CaptionButton inherits Rectangle {
        in property <string> glyph;
        width: 46px;
        Glyph { text: root.glyph; font-size: 10px; }
    }

    export component Desktop inherits Window {
        in property <image> content;
        in property <image> cursor;
        in property <length> cursor-x;
        in property <length> cursor-y;
        in property <bool> window-open: true;
        in property <bool> close-hover;
        in property <bool> taskbar-hover;

        background: @linear-gradient(135deg, #10264a 0%, #19508c 55%, #5fa8d3 100%);
        default-font-family: "Segoe UI";

        if root.window-open: Rectangle {
            x: 268px;
            y: 48px;
            width: 1000px;
            height: 712px;
            border-radius: 8px;
            background: #202020;
            drop-shadow-blur: 32px;
            drop-shadow-offset-y: 12px;
            drop-shadow-color: #00000080;

            Image {
                x: 10px;
                y: 8px;
                width: 16px;
                height: 16px;
                source: @image-url("../ui/icon.svg");
            }
            Text {
                x: 34px;
                y: 0;
                height: 32px;
                text: "Lístečky";
                color: white;
                font-size: 12px;
                vertical-alignment: center;
            }
            HorizontalLayout {
                x: parent.width - 138px;
                y: 0;
                height: 32px;
                CaptionButton { glyph: "\u{E921}"; }
                CaptionButton { glyph: "\u{E922}"; }
                CaptionButton {
                    glyph: "\u{E8BB}";
                    border-top-right-radius: 8px;
                    background: root.close-hover ? #c42b1c : transparent;
                }
            }
            Image {
                y: 32px;
                width: 1000px;
                height: 680px;
                source: root.content;
            }
        }

        Rectangle {
            y: parent.height - 48px;
            height: 48px;
            background: #1c2430;

            HorizontalLayout {
                alignment: center;
                Rectangle {
                    width: 44px;
                    for i in 4: Rectangle {
                        x: 12px + mod(i, 2) * 10.4px;
                        y: 14px + floor(i / 2) * 10.4px;
                        width: 9.6px;
                        height: 9.6px;
                        background: #4cc2ff;
                    }
                }
                Glyph { width: 44px; text: "\u{E721}"; font-size: 18px; }
                Rectangle {
                    width: 44px;
                    Rectangle {
                        width: 40px;
                        height: 40px;
                        border-radius: 4px;
                        background: root.window-open || root.taskbar-hover ? #ffffff1c : transparent;
                    }
                    Image { width: 24px; height: 24px; source: @image-url("../ui/icon.svg"); }
                    if root.window-open: Rectangle {
                        y: 41px;
                        width: 16px;
                        height: 3px;
                        border-radius: 1.5px;
                        background: #4cc2ff;
                    }
                }
            }

            HorizontalLayout {
                x: parent.width - self.width - 12px;
                width: self.preferred-width;
                spacing: 12px;
                Glyph { text: "\u{E701}"; font-size: 15px; }
                Glyph { text: "\u{E767}"; font-size: 15px; }
                Text {
                    text: "16:20\n22.12.2026";
                    color: white;
                    font-size: 12px;
                    horizontal-alignment: right;
                    vertical-alignment: center;
                }
            }
        }

        Image {
            x: root.cursor-x;
            y: root.cursor-y;
            width: self.source.width * 1phx;
            height: self.source.height * 1phx;
            source: root.cursor;
        }
    }
}

struct Offscreen {
    /// Okno naposledy vytvořené komponenty.
    window: Rc<RefCell<Option<Rc<MinimalSoftwareWindow>>>>,
    clock: Rc<Cell<Duration>>,
}

impl Platform for Offscreen {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
        *self.window.borrow_mut() = Some(window.clone());
        Ok(window)
    }
    fn duration_since_start(&self) -> Duration {
        self.clock.get()
    }
}

struct Cursor {
    image: Image,
    hotspot: (f32, f32),
}

/// Načte 32bitovou variantu kurzoru Windows o velikosti `CURSOR_SIZE`.
fn load_cursor(name: &str) -> Result<Cursor, Box<dyn Error>> {
    let path = PathBuf::from(std::env::var("SystemRoot")?)
        .join("Cursors")
        .join(name);
    let data = std::fs::read(path)?;
    let entry = data[6..]
        .as_chunks::<16>()
        .0
        .iter()
        .take(data[4] as usize)
        .find(|e| e[0] as u32 == CURSOR_SIZE)
        .ok_or("kurzor nemá požadovanou velikost")?;
    let hotspot = (entry[4] as f32 / SCALE, entry[6] as f32 / SCALE);
    // Za 40bajtovou hlavičkou jsou řádky BGRA odspodu nahoru.
    let start = u32::from_le_bytes(entry[12..16].try_into()?) as usize + 40;
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(CURSOR_SIZE, CURSOR_SIZE);
    let size = CURSOR_SIZE as usize;
    let rows = data[start..start + size * size * 4]
        .chunks_exact(size * 4)
        .rev();
    for (pixel, p) in buffer
        .make_mut_slice()
        .iter_mut()
        .zip(rows.flat_map(|row| row.as_chunks::<4>().0))
    {
        *pixel = Rgba8Pixel::new(p[2], p[1], p[0], p[3]);
    }
    Ok(Cursor {
        image: Image::from_rgba8(buffer),
        hotspot,
    })
}

/// Textový kurzor Windows nemá v souboru, je zabudovaný v systému.
fn text_cursor() -> Cursor {
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(11, 23);
    for (i, pixel) in buffer.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = (i % 11, i / 11);
        let serif = (y == 0 || y == 22) && x != 5 && (1..10).contains(&x);
        if serif || (x == 5 && (1..22).contains(&y)) {
            *pixel = Rgba8Pixel::new(0, 0, 0, 255);
        }
    }
    Cursor {
        image: Image::from_rgba8(buffer),
        hotspot: (5.0 / SCALE, 11.0 / SCALE),
    }
}

struct Demo {
    data: PathBuf,
    new_window: Rc<RefCell<Option<Rc<MinimalSoftwareWindow>>>>,
    desktop: Desktop,
    desktop_window: Rc<MinimalSoftwareWindow>,
    app: App,
    window: Rc<MinimalSoftwareWindow>,
    clock: Rc<Cell<Duration>>,
    pixels: Vec<Rgb8Pixel>,
    app_pixels: Vec<Rgb8Pixel>,
    arrow: Cursor,
    hand: Cursor,
    drag: Cursor,
    text: Cursor,
    /// Poloha myši vůči obsahu okna aplikace.
    mouse: (f32, f32),
    /// Při tažení drží okno kurzor, i když myš přejede nad jiný prvek.
    dragging: bool,
    seed: u32,
    ffmpeg: Child,
}

type Res = Result<(), Box<dyn Error>>;

fn open_app(
    data: &std::path::Path,
    new_window: &RefCell<Option<Rc<MinimalSoftwareWindow>>>,
) -> Result<(App, Rc<MinimalSoftwareWindow>), Box<dyn Error>> {
    let app = create_app(data.to_owned())?;
    app.show()?;
    let window = new_window.take().ok_or("okno nevzniklo")?;
    window.dispatch_event(WindowEvent::ScaleFactorChanged {
        scale_factor: SCALE,
    });
    window.set_size(PhysicalSize::new(APP_WIDTH, APP_HEIGHT));
    window.dispatch_event(WindowEvent::WindowActiveChanged(true));
    Ok((app, window))
}

impl Demo {
    fn frame(&mut self) -> Res {
        self.clock
            .set(self.clock.get() + Duration::from_secs(1) / FPS);
        slint::platform::update_timers_and_animations();

        let changed = self.window.draw_if_needed(|renderer| {
            renderer.render(&mut self.app_pixels, APP_WIDTH as usize);
        });
        if changed {
            self.desktop.set_content(window_content(&self.app_pixels));
        }

        let (x, y) = self.mouse;
        let open = self.desktop.get_window_open();
        self.desktop
            .set_close_hover(open && (954.0..1000.0).contains(&x) && (-32.0..0.0).contains(&y));
        self.desktop
            .set_taskbar_hover((522.0..566.0).contains(&x) && y > 736.0);
        let cursor = self.cursor();
        let (left, top) = (
            x + ORIGIN.0 - cursor.hotspot.0,
            y + ORIGIN.1 - cursor.hotspot.1,
        );
        self.desktop.set_cursor(cursor.image.clone());
        self.desktop.set_cursor_x(left);
        self.desktop.set_cursor_y(top);

        self.desktop_window.draw_if_needed(|renderer| {
            renderer.render(&mut self.pixels, WIDTH as usize);
        });
        let bytes: Vec<u8> = self.pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
        self.ffmpeg.stdin.as_mut().unwrap().write_all(&bytes)?;
        Ok(())
    }

    /// Tvar kurzoru, jaký v daném místě aplikace na Windows nastaví.
    fn cursor(&self) -> &Cursor {
        if self.dragging {
            return &self.drag;
        }
        let (x, y) = self.mouse;
        if !self.desktop.get_window_open() || y < 0.0 || y > 680.0 {
            return &self.arrow;
        }
        if y < 56.0 {
            let undo = self.app.get_can_undo() && (716.0..846.0).contains(&x);
            let button = (12.0..44.0).contains(&y) && (undo || (858.0..988.0).contains(&x));
            return if button { &self.hand } else { &self.arrow };
        }
        let top = self
            .app
            .get_notes()
            .iter()
            .filter(|n| (n.x..n.x + 220.0).contains(&x) && (n.y..n.y + 190.0).contains(&(y - 56.0)))
            .max_by_key(|n| (n.pinned, n.z));
        let Some(note) = top else { return &self.arrow };
        let (dx, dy) = (x - note.x, y - 56.0 - note.y);
        if dy < 34.0 {
            match (dx - 110.0).abs() < 14.0 {
                true => &self.hand,
                false if note.pinned => &self.arrow,
                false => &self.drag,
            }
        } else if (44.0..150.0).contains(&dy) && (14.0..206.0).contains(&dx) {
            &self.text
        } else if (156.0..184.0).contains(&dy)
            && ((8.0..138.0).contains(&dx) || (156.0..212.0).contains(&dx))
        {
            &self.hand
        } else {
            &self.arrow
        }
    }

    /// Opakovatelná „náhoda“ 0..1, aby pohyb a psaní nebyly strojově pravidelné.
    fn random(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (self.seed >> 16) as f32 / 65536.0
    }

    fn wait(&mut self, seconds: f32) -> Res {
        for _ in 0..(seconds * FPS as f32).round() as u32 {
            self.frame()?;
        }
        Ok(())
    }

    fn position(&self) -> LogicalPosition {
        LogicalPosition::new(self.mouse.0, self.mouse.1)
    }

    /// Plynulý pohyb po mírném oblouku; delší vzdálenost trvá déle.
    fn move_to(&mut self, x: f32, y: f32) -> Res {
        let from = self.mouse;
        let (dx, dy) = (x - from.0, y - from.1);
        let seconds = 0.35 + dx.hypot(dy) / 1300.0 + self.random() * 0.15;
        let bend = (self.random() - 0.5) * 0.2;
        let steps = (seconds * FPS as f32) as u32;
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            let eased = t * t * t * (10.0 - 15.0 * t + 6.0 * t * t);
            let arc = bend * (eased * std::f32::consts::PI).sin();
            self.mouse = if i == steps {
                (x, y)
            } else {
                (
                    from.0 + dx * eased - dy * arc,
                    from.1 + dy * eased + dx * arc,
                )
            };
            let event = if self.mouse.1 >= 0.0 {
                WindowEvent::PointerMoved {
                    position: self.position(),
                }
            } else {
                WindowEvent::PointerExited
            };
            self.window.dispatch_event(event);
            self.frame()?;
        }
        Ok(())
    }

    fn press(&mut self) -> Res {
        let (position, button) = (self.position(), PointerEventButton::Left);
        self.window
            .dispatch_event(WindowEvent::PointerPressed { position, button });
        self.wait(0.1)
    }

    fn release(&mut self) -> Res {
        let (position, button) = (self.position(), PointerEventButton::Left);
        self.window
            .dispatch_event(WindowEvent::PointerReleased { position, button });
        self.wait(0.1)
    }

    fn click(&mut self, (x, y): (f32, f32)) -> Res {
        self.move_to(x, y)?;
        self.wait(0.15)?;
        self.press()?;
        self.release()?;
        self.wait(0.5)
    }

    fn drag(&mut self, from: (f32, f32), to: (f32, f32)) -> Res {
        self.move_to(from.0, from.1)?;
        self.wait(0.15)?;
        self.dragging = std::ptr::eq(self.cursor(), &self.drag);
        self.press()?;
        self.move_to(to.0, to.1)?;
        self.wait(0.1)?;
        self.dragging = false;
        self.release()?;
        self.wait(0.4)
    }

    fn type_text(&mut self, text: &str) -> Res {
        for c in text.chars() {
            let text = if c == '\n' {
                Key::Return.into()
            } else {
                SharedString::from(c)
            };
            self.window
                .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            self.window
                .dispatch_event(WindowEvent::KeyReleased { text });
            let pause = 0.06 + self.random() * 0.1 + if c.is_whitespace() { 0.06 } else { 0.0 };
            self.wait(pause)?;
        }
        self.wait(0.5)
    }

    fn note(&self, index: usize) -> Note {
        self.app
            .get_notes()
            .row_data(index)
            .expect("lísteček neexistuje")
    }

    /// Bod v okně podle pozice uvnitř lístečku; nástěnka začíná pod lištou.
    fn at(&self, index: usize, dx: f32, dy: f32) -> (f32, f32) {
        let note = self.note(index);
        (note.x + dx, note.y + 56.0 + dy)
    }

    /// Zavře okno křížkem a aplikaci znovu otevře z hlavního panelu.
    fn restart(&mut self) -> Res {
        self.move_to(977.0, -16.0)?;
        self.wait(0.4)?;
        self.app.hide()?;
        self.desktop.set_window_open(false);
        self.wait(0.8)?;
        self.move_to(544.0, 760.0)?;
        self.wait(0.4)?;
        (self.app, self.window) = open_app(&self.data, &self.new_window)?;
        self.desktop.set_window_open(true);
        self.wait(0.6)
    }
}

/// Obsah okna se zaoblenými spodními rohy jako ve Windows 11.
fn window_content(pixels: &[Rgb8Pixel]) -> Image {
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(APP_WIDTH, APP_HEIGHT);
    let radius = 8.0 * SCALE;
    let (width, height) = (APP_WIDTH as f32, APP_HEIGHT as f32);
    for (i, (out, p)) in buffer.make_mut_slice().iter_mut().zip(pixels).enumerate() {
        let x = (i as u32 % APP_WIDTH) as f32 + 0.5;
        let y = (i as u32 / APP_WIDTH) as f32 + 0.5;
        let dx = (radius - x.min(width - x)).max(0.0);
        let dy = (radius - (height - y)).max(0.0);
        let alpha = (radius + 0.5 - dx.hypot(dy)).clamp(0.0, 1.0);
        *out = Rgba8Pixel::new(p.r, p.g, p.b, (alpha * 255.0) as u8);
    }
    Image::from_rgba8(buffer)
}

fn main() -> Res {
    let mut args = std::env::args().skip(1);
    let (Some(ffmpeg), Some(output)) = (args.next(), args.next()) else {
        return Err("použití: demo <cesta k ffmpeg> <výstup.mp4>".into());
    };

    let new_window = Rc::new(RefCell::new(None));
    let clock = Rc::new(Cell::new(Duration::ZERO));
    slint::platform::set_platform(Box::new(Offscreen {
        window: new_window.clone(),
        clock: clock.clone(),
    }))?;

    let desktop = Desktop::new()?;
    desktop.show()?;
    let desktop_window = new_window.take().ok_or("plocha nevznikla")?;
    desktop_window.dispatch_event(WindowEvent::ScaleFactorChanged {
        scale_factor: SCALE,
    });
    desktop_window.set_size(PhysicalSize::new(WIDTH, HEIGHT));

    let data = std::env::temp_dir().join(format!("listecky-demo-{}.json", std::process::id()));
    let (app, window) = open_app(&data, &new_window)?;

    let ffmpeg = Command::new(ffmpeg)
        .args([
            "-y",
            "-loglevel",
            "error",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
        ])
        .args([
            "-s",
            &format!("{WIDTH}x{HEIGHT}"),
            "-r",
            &FPS.to_string(),
            "-i",
            "-",
        ])
        .args([
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-crf",
            "20",
            "-movflags",
            "+faststart",
        ])
        .arg(output)
        .stdin(Stdio::piped())
        .spawn()?;

    let mut demo = Demo {
        data: data.clone(),
        new_window,
        desktop,
        desktop_window,
        app,
        window,
        clock,
        pixels: vec![Rgb8Pixel::default(); (WIDTH * HEIGHT) as usize],
        app_pixels: vec![Rgb8Pixel::default(); (APP_WIDTH * APP_HEIGHT) as usize],
        arrow: load_cursor("aero_arrow.cur")?,
        hand: load_cursor("aero_link.cur")?,
        drag: load_cursor("aero_move.cur")?,
        text: text_cursor(),
        mouse: (620.0, 480.0),
        dragging: false,
        seed: 7,
        ffmpeg,
    };
    scenario(&mut demo)?;

    drop(demo.ffmpeg.stdin.take());
    let status = demo.ffmpeg.wait()?;
    std::fs::remove_file(data)?;
    if status.success() {
        Ok(())
    } else {
        Err("FFmpeg skončil s chybou".into())
    }
}

fn scenario(d: &mut Demo) -> Res {
    const NEW_NOTE: (f32, f32) = (920.0, 28.0);
    const UNDO: (f32, f32) = (780.0, 28.0);

    // Dvojklik na nástěnku přidá lísteček a rovnou se do něj píše.
    d.wait(1.2)?;
    d.move_to(90.0, 130.0)?;
    d.wait(0.2)?;
    for _ in 0..2 {
        d.press()?;
        d.release()?;
    }
    d.type_text("Nakoupit\n- mléko\n- rohlíky")?;

    // Další lístečky tlačítkem, přetažení na místo.
    d.click(NEW_NOTE)?;
    d.type_text("Odevzdat úkol z programování")?;
    d.drag(d.at(1, 50.0, 17.0), (450.0, 150.0))?;
    d.click(NEW_NOTE)?;
    assert_eq!(d.app.get_notes().row_count(), 3);
    d.type_text("Zavolat babičce")?;
    d.drag(d.at(2, 50.0, 17.0), (720.0, 260.0))?;

    // Změna barvy a odškrtnutí hotového úkolu.
    d.click(d.at(2, 21.0 + 3.0 * 26.0, 170.0))?;
    assert_eq!(d.note(2).color, 3);
    d.click(d.at(0, 170.0, 170.0))?;
    assert!(d.note(0).done);
    d.wait(0.4)?;

    // Připnutý lísteček drží na místě a leží nad ostatními.
    d.click(d.at(1, 110.0, 17.0))?;
    assert!(d.note(1).pinned);
    let before = d.note(1);
    d.drag(d.at(1, 40.0, 17.0), (400.0, 400.0))?;
    assert_eq!(d.note(1), before);
    d.drag(d.at(2, 50.0, 17.0), (560.0, 230.0))?;
    d.wait(0.6)?;
    // Chytá se za okraj, který připnutý lísteček nezakrývá.
    d.drag(d.at(2, 180.0, 17.0), (850.0, 330.0))?;
    assert_eq!((d.note(2).x, d.note(2).y), (670.0, 257.0));

    // Smazání a vrácení.
    d.click(d.at(0, 198.0, 170.0))?;
    assert_eq!(d.app.get_notes().row_count(), 2);
    d.wait(0.5)?;
    d.click(UNDO)?;
    assert_eq!(d.app.get_notes().row_count(), 3);
    assert!(d.note(2).done);
    d.wait(0.4)?;

    // Po zavření a novém spuštění zůstanou lístečky na svých místech.
    let notes: Vec<Note> = d.app.get_notes().iter().collect();
    d.restart()?;
    assert_eq!(d.app.get_notes().iter().collect::<Vec<_>>(), notes);
    d.move_to(560.0, 480.0)?;
    d.wait(2.0)
}
