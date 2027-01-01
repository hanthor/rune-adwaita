//! `tuna-passwords [FILE]`.

use adw::prelude::*;
use tuna_passwords::app::{Passwords, file_in};
use tuna_passwords::store::Store;

fn main() {
    let args: Vec<_> = std::env::args().collect();
    Application::<Passwords>::new("org.tunaos.Passwords", "Passwords")
        .size(980.0, 680.0)
        .scenes(tuna_passwords::scenes::ALL)
        .single()
        .run(move |handle| {
            let mut app = Passwords::new(Store::load(), Some(handle));
            if let Some(path) = file_in(&args) {
                app.start_with(path);
            }
            app
        });
}
