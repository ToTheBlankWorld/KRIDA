/**
 * The decorative ambient backdrop behind the console.
 *
 * Liquid Glass bends and frosts what is behind it. Over a flat ink page the
 * controls read as faint outlines, so the shell and the sign-in screen mount
 * this fixed layer instead: rich radial colour and a faint operations grid. It
 * carries `data-glisse-backdrop` so Glisse captures it as the refraction source
 * in every browser, and it is hidden from assistive technology.
 */
export function GlassBackdrop() {
  return <div className="glass-backdrop" data-glisse-backdrop="" aria-hidden="true" />;
}
