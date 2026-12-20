import { Avatar, AvatarFallback, AvatarImage } from "@/components/ui/avatar";
import { cn } from "@/lib/utils";
import { initials } from "@/ui/inbox";

/** The app's icon, served from public/. */
export const APP_ICON = "/app-icon.png";

const GLYPH = /^(?:\p{RI}{2}|\p{Extended_Pictographic}[\uFE0F\u{1F3FB}-\u{1F3FF}]?(?:\u200D\p{Extended_Pictographic}[\uFE0F\u{1F3FB}-\u{1F3FF}]?)*)/u;

/** The first user-perceived character of a name, so an emoji stays whole. */
export function firstGlyph(title: string): string {
  const text = title.trim();
  if (!text) return "";
  const m = text.match(GLYPH);
  return (m ? m[0] : Array.from(text)[0]).toUpperCase();
}

/**
 * Pictures already shown once. A chat head that mounts again (the window
 * opens, the list reorders) draws these straight away instead of showing the
 * letter until the browser has decoded the picture a second time.
 */
const LOADED_MAX = 200;
const loaded = new Set<string>();
function remember(picture: string, status: string) {
  // Only drawn pictures: an address can expire and then draw nothing.
  if (status !== "loaded" || !picture.startsWith("data:")) return;
  loaded.delete(picture);
  loaded.add(picture);
  if (loaded.size > LOADED_MAX) loaded.delete(loaded.values().next().value as string);
}

/** A stable background per name: the same group always gets the same color. */
export function groupColor(title: string): string {
  let h = 0;
  for (const ch of title) h = (h * 31 + ch.codePointAt(0)!) >>> 0;
  return `hsl(${h % 360} 55% 42%)`;
}

/**
 * A chat's picture. It is never see-through: the avatar sits on a solid
 * background, so a picture with transparent parts, or one still loading, does
 * not show what is behind it. A group without a picture of its own is drawn as
 * a colored tile with the first character of its name (an emoji counts as one);
 * a person without one as their initials.
 */
export function ChatAvatar({ title, picture, group = false, className, size }: {
  title: string;
  picture: string | null;
  group?: boolean;
  className?: string;
  size?: number;
}) {
  const known = picture !== null && loaded.has(picture);
  return (
    <Avatar aria-hidden="true" className={cn("bg-secondary", size ? "" : "size-10", className)}
      style={size ? { width: size, height: size } : undefined}>
      {picture && known && (
        <img src={picture} alt="" referrerPolicy="no-referrer" className="aspect-square size-full rounded-full object-cover" />
      )}
      {picture && !known && (
        <AvatarImage src={picture} alt="" referrerPolicy="no-referrer"
          onLoadingStatusChange={(status) => remember(picture, status)} />
      )}
      {!known && (
        <AvatarFallback
          className={group ? "text-sm font-semibold text-white" : "bg-secondary text-sm font-semibold text-secondary-foreground"}
          style={group ? { backgroundColor: groupColor(title) } : undefined}>
          {group
            ? firstGlyph(title) || "?"
            : initials(title) || "?"}
        </AvatarFallback>
      )}
    </Avatar>
  );
}
