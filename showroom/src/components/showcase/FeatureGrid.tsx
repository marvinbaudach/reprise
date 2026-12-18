import { useCallback, useState } from 'react';
import {
  DESKTOP_FEATURES,
  FEATURE_CAPTURES,
  type Feature,
  PHONE_FEATURES,
} from '../../data/features';
import { FEATURE_SIZES } from '../../data/showcase';
import { Lightbox } from './Lightbox';
import { PhoneEffects } from './PhoneEffects';
import { ShotTile } from './ShotTile';
import './features.css';

interface FeatureListProps {
  readonly features: readonly Feature[];
  readonly offset: number;
  readonly variant: 'desktop' | 'phone';
  readonly onOpen: (index: number, trigger: HTMLButtonElement) => void;
}

function FeatureList({ features, offset, variant, onOpen }: FeatureListProps) {
  // The phone grid sits under its own h3, so its tile titles are one level down.
  const Title = variant === 'phone' ? 'h4' : 'h3';
  return (
    <ul className={`feature-grid feature-grid--${variant}`}>
      {features.map((entry, index) => (
        <li className="feature" key={entry.capture.id}>
          <ShotTile
            capture={entry.capture}
            sizes={FEATURE_SIZES[variant]}
            variant={variant}
            onOpen={(trigger) => onOpen(offset + index, trigger)}
          >
            {variant === 'phone' && <PhoneEffects capture={entry.capture} />}
          </ShotTile>
          <Title className="feature__title">{entry.title}</Title>
          <p className="feature__summary">{entry.summary}</p>
        </li>
      ))}
    </ul>
  );
}

export function FeatureGrid() {
  const [activeIndex, setActiveIndex] = useState<number | null>(null);
  const [returnFocus, setReturnFocus] = useState<HTMLButtonElement | null>(null);
  const close = useCallback(() => setActiveIndex(null), []);
  const next = useCallback(
    () =>
      setActiveIndex((current) =>
        current === null ? null : (current + 1) % FEATURE_CAPTURES.length,
      ),
    [],
  );
  const previous = useCallback(
    () =>
      setActiveIndex((current) =>
        current === null ? null : (current - 1 + FEATURE_CAPTURES.length) % FEATURE_CAPTURES.length,
      ),
    [],
  );
  const open = (index: number, trigger: HTMLButtonElement) => {
    setReturnFocus(trigger);
    setActiveIndex(index);
  };

  return (
    <section id="features" className="section frame" aria-labelledby="features-heading">
      <h2 id="features-heading" className="section__title">
        Everything you listen to, in one place.
      </h2>
      <FeatureList features={DESKTOP_FEATURES} offset={0} variant="desktop" onOpen={open} />
      <h3 className="section__subhead">On your phone</h3>
      <FeatureList
        features={PHONE_FEATURES}
        offset={DESKTOP_FEATURES.length}
        variant="phone"
        onOpen={open}
      />
      {activeIndex !== null && (
        <Lightbox
          activeIndex={activeIndex}
          captures={FEATURE_CAPTURES}
          returnFocus={returnFocus}
          onClose={close}
          onNext={next}
          onPrevious={previous}
        />
      )}
    </section>
  );
}
