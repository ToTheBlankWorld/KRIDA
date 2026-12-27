import { Switch as GlassSwitch } from "../liquid-glass/controls/Switch";

/**
 * KRIDA's on/off switch, now Liquid Glass UI's `Switch`.
 *
 * The control is the kit's liquid-glass switch: a frosted knob with a
 * press-lens that swells and refracts the track while it travels, drag/flick
 * support and keyboard toggling via UI SDK. The old Radix square switch is
 * retired so every switch in the console shares one material.
 */
function Switch({
  checked,
  onCheckedChange,
  disabled,
  name,
  label,
  size = "md",
  color,
}: {
  checked?: boolean;
  onCheckedChange?: (checked: boolean) => void;
  disabled?: boolean;
  name?: string;
  label?: string;
  size?: "sm" | "md" | "lg";
  color?: string;
  className?: string;
}) {
  return (
    <GlassSwitch
      checked={checked ?? false}
      onChange={onCheckedChange}
      disabled={disabled}
      name={name}
      label={label ?? ""}
      size={size}
      color={color}
    />
  );
}

export { Switch };
