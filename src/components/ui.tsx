import { Clapperboard, Image, MessageCircle } from "lucide-react";
import type { ButtonHTMLAttributes, ReactNode } from "react";
import { makesPictures, makesVideos, type Category, type Rating } from "../lib/api";
import { RATINGS } from "../lib/format";

const STYLES = {
  primary: "bg-white text-black hover:bg-[#dcdce0] active:bg-[#c8c8ce]",
  secondary: "border border-line-bright bg-navy/70 hover:bg-raised",
  quiet: "text-muted hover:bg-raised hover:text-text",
  danger: "bg-[#c93a45] text-white hover:bg-[#d64b56]",
};

export function Button({
  kind = "secondary",
  large,
  className = "",
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & { kind?: keyof typeof STYLES; large?: boolean }) {
  const scale = large ? "h-12 rounded-2xl px-6 text-base" : "h-9 rounded-xl px-4 text-sm";
  return (
    <button
      type="button"
      className={`inline-flex shrink-0 items-center justify-center gap-2 font-semibold whitespace-nowrap transition-colors disabled:opacity-45 ${scale} ${STYLES[kind]} ${className}`}
      {...props}
    />
  );
}

export function IconButton({ label, className = "", ...props }: ButtonHTMLAttributes<HTMLButtonElement> & { label: string }) {
  return (
    <button
      type="button"
      title={label}
      aria-label={label}
      className={`grid size-8 shrink-0 place-items-center rounded-lg text-muted transition-colors hover:bg-raised hover:text-text ${className}`}
      {...props}
    />
  );
}

/** What the button to start using a model says. */
export function UseLabel({ model }: { model: { categories: Category[] } }) {
  if (makesVideos(model)) return <><Clapperboard size={16} /> Create</>;
  if (makesPictures(model)) return <><Image size={16} /> Create</>;
  return <><MessageCircle size={16} /> Chat</>;
}

export function RatingLabel({ rating }: { rating: Rating }) {
  const { label, dot, text } = RATINGS[rating];
  return (
    <span className={`inline-flex items-center gap-2 text-sm font-medium whitespace-nowrap ${text}`}>
      <span className={`size-2 rounded-full ${dot}`} aria-hidden />
      {label}
    </span>
  );
}

export function Page({ title, intro, action, children }: { title: string; intro: ReactNode; action?: ReactNode; children: ReactNode }) {
  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto max-w-[56rem] px-8 pt-10 pb-16">
        <header className="mb-8 flex items-start justify-between gap-6">
          <div>
            <h1 className="text-[1.75rem] leading-tight font-bold tracking-tight">{title}</h1>
            <p className="mt-2 max-w-[60ch] text-muted">{intro}</p>
          </div>
          {action}
        </header>
        {children}
      </div>
    </div>
  );
}
