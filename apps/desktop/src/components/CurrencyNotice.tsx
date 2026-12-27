interface Props {
  /** Places with an open currency sign check. */
  places: number;
  onReplace: () => void;
  onIgnore: () => void;
}

/** One action for a rupee sign the PDF stores as a letter in every table header. */
export function CurrencyNotice({ places, onReplace, onIgnore }: Props) {
  return (
    <div className="banner" role="region" aria-label="Rupee sign">
      <span>{places === 1 ? "1 place looks" : `${places} places look`} like ₹ stored as another character, such as 'C'.</span>
      <button type="button" className="solid" onClick={onReplace}>Replace all with ₹</button>
      <button type="button" className="outline" onClick={onIgnore}>Ignore all</button>
    </div>
  );
}
