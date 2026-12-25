import { Switch as GlisseSwitch } from "glisse";

/**
 * The on/off control, drawn by Glisse's Liquid Glass Switch.
 *
 * Glisse already speaks `checked` / `defaultChecked` / `onCheckedChange`, so
 * call sites are unchanged. Its thumb is a lens of clear glass while held.
 */
function Switch(props: React.ComponentProps<typeof GlisseSwitch>) {
  return <GlisseSwitch {...props} />;
}

export { Switch };
