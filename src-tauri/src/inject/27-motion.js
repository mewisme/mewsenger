// Whether the app wants movement (see motion.rs); the page's own effects
// follow it through the data-mew-motion attribute.
const applyMotion = () => {
  const root = document.documentElement;
  if (!root) {
    document.addEventListener('DOMContentLoaded', applyMotion, { once: true });
    return;
  }
  root.setAttribute('data-mew-motion', mewPrefs.get('motion') === 'reduce' ? 'reduce' : 'full');
};
applyMotion();
mewPrefs.onChange(applyMotion);
