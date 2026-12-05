import { AutomationSection } from './components/chapters/AutomationSection';
import { ContributeSection } from './components/chapters/ContributeSection';
import { DetailsSection } from './components/chapters/DetailsSection';
import { Hero } from './components/chapters/Hero';
import { InstallSection } from './components/chapters/InstallSection';
import { SiteFooter } from './components/chapters/SiteFooter';
import { UnderTheHood } from './components/chapters/UnderTheHood';
import { Backdrop } from './components/chrome/Backdrop';
import { ScrollProgress } from './components/chrome/ScrollProgress';
import { SiteHeader } from './components/chrome/SiteHeader';
import { FeatureGrid } from './components/showcase/FeatureGrid';
import { ShowreelFilm } from './components/showcase/ShowreelFilm';
import { usePageChoreography } from './hooks/usePageChoreography';
import { useReducedMotion } from './hooks/useReducedMotion';
import './styles/global.css';
import './styles/portfolio.css';

export function App() {
  const reduced = useReducedMotion();
  usePageChoreography(reduced);

  return (
    <div id="showroom-root" className="page">
      <a className="skip-link" href="#main-content">
        Skip to the showroom
      </a>
      <Backdrop />
      <ScrollProgress />
      <SiteHeader />
      <main id="main-content" tabIndex={-1}>
        <Hero />
        <ShowreelFilm />
        <FeatureGrid />
        <DetailsSection reducedMotion={reduced} />
        <InstallSection />
        <AutomationSection />
        <ContributeSection />
        <UnderTheHood />
      </main>
      <SiteFooter />
    </div>
  );
}
