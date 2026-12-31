import { Component, type ReactNode } from "react";
import { t } from "@/i18n";
import { Button, Empty } from "./base";

interface Props {
  children: ReactNode;
  /** A new value gives the children another chance, for example a new page. */
  resetKey?: unknown;
  /** Shows nothing instead of a message, for decoration. */
  silent?: boolean;
}

/** Keeps a mistake in one part from taking the whole window down. */
export class ErrorBoundary extends Component<Props, { error: Error | null }> {
  state = { error: null as Error | null };

  static getDerivedStateFromError(error: Error) {
    return { error };
  }

  componentDidUpdate(before: Props) {
    if (this.state.error && before.resetKey !== this.props.resetKey) this.setState({ error: null });
  }

  render() {
    const { error } = this.state;
    if (!error) return this.props.children;
    if (this.props.silent) return null;
    return (
      <Empty title={t("This page ran into a problem")} text={error.message}>
        <Button onClick={() => this.setState({ error: null })}>{t("Try again")}</Button>
      </Empty>
    );
  }
}
