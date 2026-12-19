import { Avatar, AvatarFallback, AvatarImage } from "@/components/ui/avatar";
import { cn } from "@/lib/utils";
import { initials } from "@/ui/inbox";

/** A chat's picture, or the initials of its name until the picture loads (or when it never does). */
export function ChatAvatar({ title, picture, className, size }: { title: string; picture: string | null; className?: string; size?: number }) {
  return (
    <Avatar aria-hidden="true" className={cn(size ? "" : "size-10", className)}
      style={size ? { width: size, height: size } : undefined}>
      {picture && <AvatarImage src={picture} alt="" referrerPolicy="no-referrer" />}
      <AvatarFallback className="bg-primary/15 text-sm font-semibold text-primary">
        {initials(title) || "?"}
      </AvatarFallback>
    </Avatar>
  );
}
