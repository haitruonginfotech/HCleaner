import { cn } from '../lib/cn';

/** The approved HCleaner seal mascot. The SVG files are used unchanged; the variant follows the theme. */
export function Mascot({ size = 48, className }: { size?: number; className?: string }) {
  return (
    <span className={cn('relative inline-block shrink-0', className)} style={{ width: size, height: size }} aria-hidden>
      <img src="/logo-light.svg" alt="" width={size} height={size} className="dark:hidden" draggable={false} />
      <img src="/logo-dark.svg" alt="" width={size} height={size} className="hidden dark:block" draggable={false} />
    </span>
  );
}
