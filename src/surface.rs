use std::error::Error;
use std::num::NonZeroU32;
use std::sync::Arc;

#[cfg(target_os = "linux")]
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use winit::window::Window;

use crate::window_chrome::TRANSPARENT;

pub enum WindowSurface {
    #[cfg(target_os = "linux")]
    WaylandArgb(Box<wayland::WaylandArgbSurface>),
    Softbuffer {
        surface: softbuffer::Surface<Arc<Window>, Arc<Window>>,
        _context: softbuffer::Context<Arc<Window>>,
    },
}

impl WindowSurface {
    pub fn new(window: Arc<Window>) -> Result<Self, Box<dyn Error>> {
        #[cfg(target_os = "linux")]
        if let (Ok(display_handle), Ok(window_handle)) =
            (window.display_handle(), window.window_handle())
        {
            if let (RawDisplayHandle::Wayland(display), RawWindowHandle::Wayland(surface)) =
                (display_handle.as_raw(), window_handle.as_raw())
            {
                return Ok(Self::WaylandArgb(Box::new(
                    wayland::WaylandArgbSurface::new(
                        window.clone(),
                        display.display.as_ptr().cast(),
                        surface.surface.as_ptr().cast(),
                    )?,
                )));
            }
        }

        let context = softbuffer::Context::new(window.clone())?;
        let surface = softbuffer::Surface::new(&context, window)?;
        Ok(Self::Softbuffer {
            surface,
            _context: context,
        })
    }

    pub fn draw(
        &mut self,
        width: u32,
        height: u32,
        render: impl FnOnce(&mut [u32], usize, usize, bool),
    ) -> Result<(), Box<dyn Error>> {
        match self {
            #[cfg(target_os = "linux")]
            Self::WaylandArgb(surface) => surface.draw(width, height, render),
            Self::Softbuffer { surface, .. } => {
                let w = NonZeroU32::new(width.max(1)).expect("width clamped to at least one");
                let h = NonZeroU32::new(height.max(1)).expect("height clamped to at least one");
                surface.resize(w, h)?;
                let mut buffer = surface.buffer_mut()?;
                let pixel_width = buffer.width().get() as usize;
                let pixel_height = buffer.height().get() as usize;
                render(&mut buffer, pixel_width, pixel_height, TRANSPARENT);
                buffer.present()?;
                Ok(())
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod wayland {
    use std::error::Error;
    use std::ffi::c_void;
    use std::fs::File;
    use std::os::fd::AsFd;
    use std::slice;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    use memmap2::MmapMut;
    use rustix::fs::{fcntl_add_seals, memfd_create, MemfdFlags, SealFlags};
    use wayland_backend::client::{Backend, ObjectId};
    use wayland_client::globals::{registry_queue_init, GlobalListContents};
    use wayland_client::protocol::{wl_buffer, wl_registry, wl_shm, wl_shm_pool, wl_surface};
    use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle};
    use winit::window::Window;

    struct WaylandState;

    pub struct WaylandArgbSurface {
        buffers: Option<(WaylandBuffer, WaylandBuffer)>,
        surface: Option<wl_surface::WlSurface>,
        shm: wl_shm::WlShm,
        qh: QueueHandle<WaylandState>,
        event_queue: EventQueue<WaylandState>,
        conn: Option<Connection>,
        _window: Arc<Window>,
    }

    impl WaylandArgbSurface {
        pub fn new(
            window: Arc<Window>,
            display_ptr: *mut c_void,
            surface_ptr: *mut c_void,
        ) -> Result<Self, Box<dyn Error>> {
            let backend = unsafe { Backend::from_foreign_display(display_ptr.cast()) };
            let conn = Connection::from_backend(backend);
            let (globals, event_queue) = registry_queue_init::<WaylandState>(&conn)?;
            let qh = event_queue.handle();
            let shm: wl_shm::WlShm = globals.bind(&qh, 1..=1, ())?;

            let surface_id = unsafe {
                ObjectId::from_ptr(wl_surface::WlSurface::interface(), surface_ptr.cast())
            }?;
            let surface = wl_surface::WlSurface::from_id(&conn, surface_id)?;

            Ok(Self {
                buffers: None,
                surface: Some(surface),
                shm,
                qh,
                event_queue,
                conn: Some(conn),
                _window: window,
            })
        }

        pub fn draw(
            &mut self,
            width: u32,
            height: u32,
            render: impl FnOnce(&mut [u32], usize, usize, bool),
        ) -> Result<(), Box<dyn Error>> {
            let w = i32::try_from(width.max(1))?;
            let h = i32::try_from(height.max(1))?;

            if let Some((_, back)) = &mut self.buffers {
                while !back.released() {
                    self.event_queue.blocking_dispatch(&mut WaylandState)?;
                }
                back.resize(w, h)?;
            } else {
                self.buffers = Some((
                    WaylandBuffer::new(&self.shm, w, h, &self.qh)?,
                    WaylandBuffer::new(&self.shm, w, h, &self.qh)?,
                ));
            }

            {
                let (_, back) = self.buffers.as_mut().expect("buffers just initialized");
                let pixels = unsafe { back.mapped_mut() };
                render(pixels, w as usize, h as usize, true);
            }

            let _ = self.event_queue.dispatch_pending(&mut WaylandState);

            let (front, back) = self.buffers.as_mut().expect("buffers initialized");
            std::mem::swap(front, back);

            let surface = self.surface.as_ref().expect("surface initialized");
            front.attach(surface);
            if surface.version() >= 4 {
                surface.damage_buffer(0, 0, w, h);
            } else {
                surface.damage(0, 0, i32::MAX, i32::MAX);
            }
            surface.commit();
            let _ = self.event_queue.flush();

            Ok(())
        }
    }

    impl Drop for WaylandArgbSurface {
        fn drop(&mut self) {
            self.buffers = None;
            self.surface = None;
            self.conn = None;
        }
    }

    struct WaylandBuffer {
        qh: QueueHandle<WaylandState>,
        tempfile: File,
        map: MmapMut,
        pool: wl_shm_pool::WlShmPool,
        pool_size: i32,
        buffer: wl_buffer::WlBuffer,
        width: i32,
        height: i32,
        released: Arc<AtomicBool>,
    }

    impl WaylandBuffer {
        fn new(
            shm: &wl_shm::WlShm,
            width: i32,
            height: i32,
            qh: &QueueHandle<WaylandState>,
        ) -> Result<Self, Box<dyn Error>> {
            let pool_size = calc_pool_size(width, height)?;
            let tempfile = create_memfile()?;
            tempfile.set_len(pool_size as u64)?;
            let map = unsafe { MmapMut::map_mut(&tempfile)? };

            let pool = shm.create_pool(tempfile.as_fd(), pool_size, qh, ());
            let released = Arc::new(AtomicBool::new(true));
            let buffer = pool.create_buffer(
                0,
                width,
                height,
                width * 4,
                wl_shm::Format::Argb8888,
                qh,
                released.clone(),
            );

            Ok(Self {
                qh: qh.clone(),
                tempfile,
                map,
                pool,
                pool_size,
                buffer,
                width,
                height,
                released,
            })
        }

        fn resize(&mut self, width: i32, height: i32) -> Result<(), Box<dyn Error>> {
            if self.width == width && self.height == height {
                return Ok(());
            }

            self.buffer.destroy();

            let size = calc_pool_size(width, height)?;
            if size > self.pool_size {
                self.tempfile.set_len(size as u64)?;
                self.pool.resize(size);
                self.pool_size = size;
                self.map = unsafe { MmapMut::map_mut(&self.tempfile)? };
            }

            self.released = Arc::new(AtomicBool::new(true));
            self.buffer = self.pool.create_buffer(
                0,
                width,
                height,
                width * 4,
                wl_shm::Format::Argb8888,
                &self.qh,
                self.released.clone(),
            );
            self.width = width;
            self.height = height;
            Ok(())
        }

        fn attach(&self, surface: &wl_surface::WlSurface) {
            self.released.store(false, Ordering::SeqCst);
            surface.attach(Some(&self.buffer), 0, 0);
        }

        fn released(&self) -> bool {
            self.released.load(Ordering::SeqCst)
        }

        unsafe fn mapped_mut(&mut self) -> &mut [u32] {
            let len = self.width as usize * self.height as usize;
            unsafe { slice::from_raw_parts_mut(self.map.as_mut_ptr() as *mut u32, len) }
        }
    }

    impl Drop for WaylandBuffer {
        fn drop(&mut self) {
            self.buffer.destroy();
            self.pool.destroy();
        }
    }

    fn create_memfile() -> Result<File, Box<dyn Error>> {
        let fd = memfd_create(
            c"ferrite-shm",
            MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING,
        )?;
        fcntl_add_seals(&fd, SealFlags::SHRINK | SealFlags::SEAL)?;
        Ok(File::from(fd))
    }

    fn calc_pool_size(width: i32, height: i32) -> Result<i32, Box<dyn Error>> {
        let byte_len = usize::try_from(width)
            .ok()
            .and_then(|w| usize::try_from(height).ok().map(|h| (w, h)))
            .and_then(|(w, h)| w.checked_mul(h))
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or("shm buffer dimensions overflow")?;
        let rounded = byte_len
            .checked_next_power_of_two()
            .unwrap_or(byte_len)
            .max(4);
        i32::try_from(rounded).map_err(|_| "shm pool size exceeds i32::MAX".into())
    }

    impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for WaylandState {
        fn event(
            _: &mut WaylandState,
            _: &wl_registry::WlRegistry,
            _: wl_registry::Event,
            _: &GlobalListContents,
            _: &Connection,
            _: &QueueHandle<WaylandState>,
        ) {
        }
    }

    impl Dispatch<wl_shm::WlShm, ()> for WaylandState {
        fn event(
            _: &mut WaylandState,
            _: &wl_shm::WlShm,
            _: wl_shm::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<WaylandState>,
        ) {
        }
    }

    impl Dispatch<wl_shm_pool::WlShmPool, ()> for WaylandState {
        fn event(
            _: &mut WaylandState,
            _: &wl_shm_pool::WlShmPool,
            _: wl_shm_pool::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<WaylandState>,
        ) {
        }
    }

    impl Dispatch<wl_buffer::WlBuffer, Arc<AtomicBool>> for WaylandState {
        fn event(
            _: &mut WaylandState,
            _: &wl_buffer::WlBuffer,
            event: wl_buffer::Event,
            released: &Arc<AtomicBool>,
            _: &Connection,
            _: &QueueHandle<WaylandState>,
        ) {
            if let wl_buffer::Event::Release = event {
                released.store(true, Ordering::SeqCst);
            }
        }
    }
}
