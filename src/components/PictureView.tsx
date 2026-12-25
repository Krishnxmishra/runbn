import { Check, Download, ImageOff } from "lucide-react";
import { useState } from "react";
import { api, pictureUrl, type Picture } from "../lib/api";
import { useApp } from "../state";

/** A finished picture in the chat. */
export function PictureView({ picture }: { picture: Picture }) {
  const { setNotice } = useApp();
  const [saved, setSaved] = useState(false);
  const [missing, setMissing] = useState(false);

  if (missing) {
    return (
      <p className="flex items-center gap-3 text-muted">
        <ImageOff size={18} /> This picture is no longer on this PC.
      </p>
    );
  }
  const save = () =>
    api
      .savePicture(picture.file, picture.prompt)
      .then(() => setSaved(true))
      .catch((error) => setNotice(String(error)));
  return (
    <figure className="w-full max-w-[32rem]">
      <img src={pictureUrl(picture.file)} alt={picture.prompt} onError={() => setMissing(true)} className="appear aspect-square w-full rounded-3xl bg-raised" />
      <figcaption className="mt-2 flex items-center justify-between text-sm text-muted">
        Made by {picture.model}
        <button type="button" onClick={() => void save()} className="inline-flex items-center gap-1.5 rounded-lg px-2 py-1 transition-colors hover:bg-raised hover:text-text">
          {saved ? <Check size={15} /> : <Download size={15} />}
          {saved ? "Saved to Downloads" : "Save"}
        </button>
      </figcaption>
    </figure>
  );
}
