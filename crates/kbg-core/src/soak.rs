//! Eight hours of fast typing through the engine, counting the memory it holds (ignored test): the
//! app runs for weeks, so nothing the engine remembers may grow without an end.
//!
//! Needs `target/packs/<code>/` as eval.rs; CI runs it.
//! `cargo test --release -p kbg-core soak_ -- --ignored --nocapture`

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use crate::corpus::{EN, Keyboard, RU, engine};
use crate::{Action, Command, Engine, Input, LayoutId, Modes};

/// Counts the bytes each thread holds: the other tests run at the same time.
struct Counting;

thread_local! {
    static HELD: Cell<isize> = const { Cell::new(0) };
}

fn count(bytes: isize) {
    HELD.set(HELD.get() + bytes);
}

// SAFETY: every call goes to the system's allocator as it came; `HELD` needs no memory itself.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size() as isize);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        count(-(layout.size() as isize));
        unsafe { System.dealloc(block, layout) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

/// A made-up word of open syllables, another one for (nearly) every `n`.
fn made_up(n: usize) -> String {
    const CONSONANTS: [char; 12] = ['к', 'н', 'в', 'с', 'т', 'р', 'л', 'м', 'п', 'д', 'б', 'г'];
    const VOWELS: [char; 5] = ['а', 'о', 'е', 'и', 'у'];
    let mut rest = n;
    let mut word = String::new();
    for _ in 0..4 {
        word.push(CONSONANTS[rest % 12]);
        rest /= 12;
        word.push(VOWELS[rest % 5]);
        rest /= 5;
    }
    word
}

struct Typist {
    engine: Engine,
    keyboard: Keyboard,
    inputs: usize,
    changes: usize,
}

impl Typist {
    fn input(&mut self, input: Input) {
        self.inputs += 1;
        for command in self.engine.handle(input, &self.keyboard) {
            match command {
                Command::SwitchLayout(layout) => self.keyboard.current.set(layout),
                Command::Replace { .. } => self.changes += 1,
                _ => {}
            }
        }
    }

    /// Types the keys of `word` in the layout `keys`, with `on` switched on.
    fn word(&mut self, keys: LayoutId, on: LayoutId, word: &str) {
        self.keyboard.current.set(on);
        for stroke in self.keyboard.strokes(keys, word).unwrap() {
            self.input(Input::Text(stroke));
        }
        self.input(Input::Space);
    }

    /// Some of everything: right words, the wrong layout, slips, replacements, a word too long to
    /// keep, corrections by hand, and a fix taken back that is new each time.
    fn round(&mut self, n: usize) {
        for word in [
            "I", "a", "the", "keyboard", "becuase", "THis", "omw", "end.",
        ] {
            self.word(EN, EN, word);
        }
        for word in ["я", "привет", "клавиатруа", "ПРивет", "конец."] {
            self.word(RU, RU, word);
        }
        self.word(RU, EN, "я");
        self.word(RU, EN, "сообщение");
        self.word(EN, RU, "keyboard");
        self.input(Input::Action(Action::ConvertLast));
        self.input(Input::Action(Action::ConvertLast));
        self.word(EN, EN, "knowlege");
        self.input(Input::Action(Action::FixTypo));
        self.word(EN, EN, &"long".repeat(40));
        for _ in 0..3 {
            self.input(Input::Backspace);
        }
        self.input(Input::Break);
        self.word(RU, EN, &made_up(n));
        self.input(Input::Action(Action::ConvertLast));
        self.input(Input::Break);
    }
}

#[test]
#[ignore = "needs the packs, and an optimized build"]
fn soak_of_a_working_day() {
    // Ten keys a second for eight hours.
    const DAY: usize = 10 * 60 * 60 * 8;
    // By then the engine remembers as many words taken back as it ever will.
    const WARM_UP: usize = 2_000;
    let mut typist = Typist {
        engine: engine(),
        keyboard: Keyboard::new(),
        inputs: 0,
        changes: 0,
    };
    typist.engine.set_modes(Modes {
        auto_switch: true,
        fix_typos: true,
        fix_case: true,
        capitals: true,
    });
    typist
        .engine
        .set_replacements(&[("omw".into(), "on my way".into())]);
    let empty = HELD.get();
    for n in 0..WARM_UP {
        typist.round(n);
    }
    let warm = HELD.get();
    (typist.inputs, typist.changes) = (0, 0);
    let mut most = warm;
    let mut n = WARM_UP;
    while typist.inputs < DAY {
        typist.round(n);
        most = most.max(HELD.get());
        n += 1;
    }
    let grown = most - warm;
    println!(
        "{} inputs, {} fixes: the engine holds {} bytes more than at its start, {grown} of them \
         since the warm-up",
        typist.inputs,
        typist.changes,
        HELD.get() - empty,
    );
    assert!(typist.changes > n - WARM_UP, "the fixes did not run");
    assert!(warm - empty > 1024, "no words taken back were remembered");
    assert!(warm - empty < 64 * 1024, "{} bytes held", warm - empty);
    // A buffer may still take its last step up; a leak of one word a round would be far more.
    assert!(grown < 1024, "{grown} bytes more after a day of typing");
}
