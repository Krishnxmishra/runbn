import running from "../assets/bunny-run.svg";
import { BUNNY, WORD_BN, WORD_RUN } from "../lib/brand";

export function Bunny({ className }: { className?: string }) {
  return (
    <svg viewBox="8 4 476 256" className={className} aria-hidden>
      <path d={BUNNY} fill="#fff" fillRule="evenodd" />
    </svg>
  );
}

/** The animated mark, for whenever something is under way. */
export function RunningBunny({ className = "" }: { className?: string }) {
  return <img src={running} alt="" className={`object-contain ${className}`} />;
}

export function Wordmark({ className }: { className?: string }) {
  return (
    <svg viewBox="4 6 614 168" className={className} role="img" aria-label="runbn">
      <path d={WORD_RUN} fill="#fff" fillRule="evenodd" />
      <path d={WORD_BN} transform="translate(347 0)" fill="#fff" fillRule="evenodd" />
    </svg>
  );
}
