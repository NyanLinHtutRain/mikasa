import { File, icons } from "lucide-react";

type Props = { name: string; size?: number };

/** Draws the lucide-react icon the backend names, or a generic file icon. */
export default function Icon({ name, size = 28 }: Props) {
  const Component = Object.hasOwn(icons, name)
    ? icons[name as keyof typeof icons]
    : File;
  return <Component aria-hidden="true" size={size} />;
}
