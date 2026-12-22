# Lístečky

Nativní úkolníček pro Windows: nástěnka, na kterou si připínáte lístečky s úkoly.

Ukázkové video: [docs/ukazka.mp4](docs/ukazka.mp4)

## Funkce

- nový lísteček dvojklikem na nástěnku, tlačítkem nebo zkratkou Ctrl+N
- psaní přímo do lístečku, přetahování za horní pruh, pět barev
- připnutí špendlíkem: lísteček drží na místě a leží nad ostatními
- odškrtnutí hotového úkolu a počítadlo zbývajících
- smazání s možností vrácení (do zavření aplikace)
- volba „Okno vždy navrchu“
- průběžné ukládání do `%APPDATA%\Listecky\listecky.json`

## Knihovny třetích stran

- [Slint](https://slint.dev): uživatelské rozhraní
- [serde](https://serde.rs) a [serde_json](https://docs.rs/serde_json): ukládání dat

## Sestavení

Potřebujete [Rust](https://rustup.rs) a linker: buď Visual Studio Build Tools (toolchain `msvc`),
nebo MinGW (toolchain `gnu`, `winget install BrechtSanders.WinLibs.POSIX.UCRT`).

```
cargo run --release
cargo test
```

Hotová aplikace je v `target\release\listecky.exe`.

## Struktura

- `src/main.rs`: spuštění, složka s daty, ochrana proti dvojímu spuštění
- `src/lib.rs`: propojení rozhraní s daty
- `src/store.rs`: načítání a ukládání, testy
- `ui/`: rozhraní ve Slintu
- `examples/demo.rs`: vytvoří ukázkové video. Skutečné rozhraní se vykresluje mimo obrazovku
  v maximalizovaném okně Windows a ovládá ho předem daný scénář: `cargo run --release --example demo -- ffmpeg docs/ukazka.mp4`
