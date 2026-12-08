import styles from "./ProgressBar.module.css";

/** Полоса прогресса. `value` от 0 до 1; `null` — неизвестно, сколько осталось. */
export function ProgressBar({ value, label }: { value: number | null; label?: string }) {
  return (
    <div className={styles.root}>
      <div
        className={styles.track}
        role="progressbar"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={value === null ? undefined : Math.round(value * 100)}
      >
        <div
          className={value === null ? styles.indeterminate : styles.fill}
          style={value === null ? undefined : { width: `${Math.min(1, value) * 100}%` }}
        />
      </div>
      {label && <span className={styles.label}>{label}</span>}
    </div>
  );
}
