//! The screens of a Wayland compositor, asked for before anything is shown.
//! The event loop learns them later than a toast needs: its card is drawn for
//! the screen, and is the first thing to show. They are asked for on a queue
//! of their own, which can be waited for.

use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::{delegate_registry, registry_handlers};
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::{Connection, QueueHandle};

struct Outputs {
    registry: RegistryState,
    outputs: OutputState,
}

/// The largest screen's size, in surface coordinates; None when the
/// compositor does not say it.
pub(super) fn largest(conn: &Connection) -> Option<(u32, u32)> {
    let (globals, mut queue) = registry_queue_init::<Outputs>(conn).ok()?;
    let mut screens = Outputs {
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &queue.handle()),
    };
    queue.roundtrip(&mut screens).ok()?;
    screens
        .outputs
        .outputs()
        .filter_map(|output| screens.outputs.info(&output)?.logical_size)
        .filter_map(|(width, height)| {
            Some((u32::try_from(width).ok()?, u32::try_from(height).ok()?))
        })
        .max_by_key(|&(width, height)| u64::from(width) * u64::from(height))
}

impl OutputHandler for Outputs {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}
}

impl ProvidesRegistryState for Outputs {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState];
}

delegate_registry!(Outputs);
smithay_client_toolkit::delegate_dispatch2!(Outputs);
