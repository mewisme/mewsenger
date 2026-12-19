import { Avatar, AvatarFallback, AvatarImage } from "@/components/ui/avatar";
import { cn } from "@/lib/utils";
import { initials } from "@/ui/inbox";

/** The app's icon, served from public/. */
export const APP_ICON = "/app-icon.png";

/**
 * A chat's picture. It is never see-through: the avatar sits on a solid
 * background, so a picture with transparent parts, or one still loading, does
 * not show what is behind it. A group without a picture of its own is drawn as
 * the app icon; a person without one as their initials.
 */
export function ChatAvatar({ title, picture, group = false, className, size }: {
  title: string;
  picture: string | null;
  group?: boolean;
  className?: string;
  size?: number;
}) {
  return (
    <Avatar aria-hidden="true" className={cn("bg-secondary", size ? "" : "size-10", className)}
      style={size ? { width: size, height: size } : undefined}>
      {picture && <AvatarImage src={picture} alt="" referrerPolicy="no-referrer" />}
      <AvatarFallback className="bg-secondary text-sm font-semibold text-secondary-foreground">
        {group
          ? <img src={APP_ICON} alt="" className="size-full object-cover" />
          : initials(title) || "?"}
      </AvatarFallback>
    </Avatar>
  );
}
