//! The factor holds for the whole program, so it has a test program to itself.

use adw::shell;
use rune::*;

#[test]
fn motions_take_longer_by_the_factor() {
    shell::set_slowdown(3.0);
    // Only the first one counts.
    shell::set_slowdown(1.0);
    let view = |here: &bool, _: &mut Cx<bool>| {
        let part = el().size(10.0, 10.0).key("part");
        el().children(here.then(|| shell::fading(part)))
    };
    let mut rt = Runtime::new(false, view, (100.0, 100.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.update(|here, tx| {
        *here = true;
        tx.animated();
    });
    rt.frame(0.0);
    let until = 3.0 * f64::from(shell::FADE);
    assert!(rt.frame(until - 0.01), "it ended too early");
    assert!(!rt.frame(0.02), "it takes longer than that");
}
