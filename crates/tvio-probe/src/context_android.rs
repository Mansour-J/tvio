//! A context with no window: the screen can be off, and is never touched.

use tvio_gl::egl::Egl;
use tvio_probe::Find;

pub fn with(run: &dyn Fn(Find) -> Result<bool, String>) -> Result<bool, String> {
    let egl = Egl::new()?;
    run(&|name| egl.find(name))
}
