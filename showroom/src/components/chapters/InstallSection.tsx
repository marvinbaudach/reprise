import { ANDROID_RELEASE_URL, FLATPAKREF_URL } from '../../data/links';
import './sections.css';

export function InstallSection() {
  return (
    <section id="install" className="section frame install" aria-labelledby="install-heading">
      <h2 id="install-heading" className="section__title">
        Get Reprise
      </h2>
      <div className="install__block">
        <h3 className="section__subhead">On the desktop</h3>
        <p>
          <a href={FLATPAKREF_URL}>Install Reprise from its Flatpak repository</a>. Updates arrive
          through GNOME Software or <code>flatpak update</code>. The Flatpak is built for x86_64
          only.
        </p>
      </div>
      <div className="install__block">
        <h3 className="section__subhead">On Android</h3>
        <p>
          <a href={ANDROID_RELEASE_URL}>Download the universal APK from the latest release</a>.
        </p>
      </div>
      <div className="install__block" id="rhythmbox">
        <h3 className="section__subhead">Coming from Rhythmbox?</h3>
        <p>
          Reprise imports ratings, play counts and last played times, date added, and playlists.
          Start the import on first run or later from Preferences.
        </p>
        <p>Automatic playlists, podcasts and radio stations are skipped.</p>
        <p>
          The Flatpak can access your XDG music directory. Music elsewhere needs a filesystem
          override before import.
        </p>
      </div>
    </section>
  );
}
