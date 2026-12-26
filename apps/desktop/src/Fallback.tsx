import { Component, type ReactNode } from "react";

/** Keeps a mistake in one screen from leaving the whole window empty. */
export default class Fallback extends Component<{ children: ReactNode }, { error: string }> {
  state = { error: "" };

  static getDerivedStateFromError(error: unknown) {
    return { error: String(error) };
  }

  render() {
    if (!this.state.error) return this.props.children;
    return (
      <div role="alert" className="space-y-3 p-6 text-sm">
        <p className="font-semibold">Questa schermata si è bloccata.</p>
        <p className="text-dim">I server non si fermano: li gestisce il motore, non questa finestra.</p>
        <p className="break-words text-rust select-text">{this.state.error}</p>
        <button className="primary" onClick={() => this.setState({ error: "" })}>
          Riprova
        </button>
      </div>
    );
  }
}
