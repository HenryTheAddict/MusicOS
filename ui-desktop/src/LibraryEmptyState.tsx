import { useId } from "react";
import { Icon } from "./components";

export default function LibraryEmptyState({ onAddFolder }: { onAddFolder: () => void }) {
  const headingId = useId();
  return (
    <section className="library-empty" aria-labelledby={headingId}>
      <Icon name="Album" />
      <h2 id={headingId}>Your library is empty</h2>
      <p>Add a folder to browse your albums, artists, and songs.</p>
      <button className="primary" type="button" onClick={onAddFolder}>
        <Icon name="Plus" />
        Add a music folder
      </button>
    </section>
  );
}
