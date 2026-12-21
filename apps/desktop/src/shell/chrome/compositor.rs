//! Paint Office pages, the draft game, aura and particles in their own effect
//! slots. With no effects on screen this stays Rune's default frame.

use rune::compose::Frame;

use crate::App;

#[derive(Default)]
pub struct AppCompositor {
    #[cfg(feature = "office")]
    office: crate::office::OfficeCompositor,
    egg: crate::egg::gpu::EggGpu,
    aura: super::aura::AuraGfx,
    particles: super::particles::Particles,
}

impl rune::Compositor<App> for AppCompositor {
    fn draws_own(&self) -> bool {
        #[cfg(feature = "office")]
        if self.office.draws_own() {
            return true;
        }
        self.egg.draws_own() || self.aura.draws_own() || self.particles.visible()
    }

    fn render(&mut self, f: &mut Frame<'_, App>) {
        #[cfg(feature = "office")]
        let office = self.office.prepare(f);
        #[cfg(not(feature = "office"))]
        let office = false;
        let egg = self.egg.prepare(f);
        let glow = self.aura.prepare(f);
        self.particles.prepare(f);
        if !office && !egg && !glow && !self.particles.visible() {
            return f.draw_ui();
        }
        let clear = f.rt.clear_color();
        f.ui.prepare(f.device, f.queue, &mut f.rt.text.atlas, &f.rt.instances, f.size);
        let (queue, device) = (f.queue, f.device);
        #[cfg(feature = "office")]
        let pages = &mut self.office;
        let egg = &mut self.egg;
        let aura = &self.aura;
        let particles = &mut self.particles;
        f.ui.draw_with(f.encoder, f.target, clear, &mut |pass, site| {
            if super::aura::is_mark(site.mark) {
                aura.draw(pass, site);
            } else if super::particles::is_mark(site.mark) {
                particles.draw(pass, site, device, queue);
            } else if crate::egg::gpu::is_mark(site.mark) {
                egg.draw(pass, site, queue, device);
            } else {
                #[cfg(feature = "office")]
                pages.draw(pass, site, queue, device);
            }
        });
    }

    fn animating(&self) -> bool {
        #[cfg(feature = "office")]
        if self.office.animating() {
            return true;
        }
        self.egg.animating() || self.aura.animating() || self.particles.animating()
    }
}
