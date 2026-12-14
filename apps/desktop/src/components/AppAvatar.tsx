import { cn } from '../lib/cn';

/** Program icon (a PNG read from the program's own icon file) or a letter tile when there is none. */
export function AppAvatar({ name, icon, size = 36 }: { name: string; icon?: string; size?: number }) {
  if (icon) {
    return (
      <img
        src={`data:image/png;base64,${icon}`}
        alt=""
        width={size}
        height={size}
        draggable={false}
        className="shrink-0 rounded-md object-contain"
        style={{ width: size, height: size }}
      />
    );
  }
  return (
    <span
      aria-hidden
      className={cn('flex shrink-0 items-center justify-center rounded-md bg-primary/10 font-semibold text-primary')}
      style={{ width: size, height: size, fontSize: size * 0.42 }}
    >
      {(name.trim()[0] ?? '?').toUpperCase()}
    </span>
  );
}
