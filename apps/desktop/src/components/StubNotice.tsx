import type { LucideIcon } from "lucide-react";

import styles from "./StubNotice.module.css";

/** Заглушка для экранов, которые появятся на следующих этапах. */
export function StubNotice({ icon: Icon, text }: { icon: LucideIcon; text: string }) {
  return (
    <div className={styles.root}>
      <Icon size={48} strokeWidth={1.25} />
      <p>{text}</p>
    </div>
  );
}
