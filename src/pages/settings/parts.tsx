// The rows settings are made of.

import type { ReactNode } from "react";
import { Switch } from "@/components/base";

export function Group({ title, text, children }: { title: string; text?: string; children: ReactNode }) {
  return (
    <section className="mb-8">
      <h2 className="text-lg font-bold">{title}</h2>
      {text && <p className="mt-0.5 max-w-prose text-dim">{text}</p>}
      <div className="glass mt-3 divide-y divide-line rounded-lg!">{children}</div>
    </section>
  );
}

export function Row({ name, text, children, stacked }: { name: string; text?: ReactNode; children?: ReactNode; stacked?: boolean }) {
  return (
    <div className={stacked ? "px-5 py-4" : "flex min-h-15 flex-wrap items-center justify-between gap-x-6 gap-y-2 px-5 py-3"}>
      <div className="min-w-48 flex-1">
        <p className="font-medium">{name}</p>
        {text && <p className="mt-0.5 max-w-prose text-[13px] text-dim">{text}</p>}
      </div>
      {children && <div className={stacked ? "mt-3" : "flex max-w-full flex-wrap items-center justify-end gap-2"}>{children}</div>}
    </div>
  );
}

export function Toggle({ name, text, on, onChange, disabled }: { name: string; text?: string; on: boolean; onChange: (on: boolean) => void; disabled?: boolean }) {
  return (
    <Row name={name} text={text}>
      <Switch label={name} on={on} onChange={onChange} disabled={disabled} />
    </Row>
  );
}
