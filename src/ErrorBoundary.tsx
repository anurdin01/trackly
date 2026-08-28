import { Component, type ErrorInfo, type ReactNode } from 'react';

type ErrorBoundaryProps = {
  children: ReactNode;
};

type ErrorBoundaryState = {
  hasError: boolean;
  message: string;
};

export class ErrorBoundary extends Component<ErrorBoundaryProps, ErrorBoundaryState> {
  state: ErrorBoundaryState = {
    hasError: false,
    message: '',
  };

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return {
      hasError: true,
      message: error.message,
    };
  }

  componentDidCatch(error: Error, errorInfo: ErrorInfo) {
    console.error('Trackly render error:', error, errorInfo);
  }

  render() {
    if (this.state.hasError) {
      return (
        <main className="error-shell">
          <section className="panel error-panel" aria-label="Render error">
            <p className="report-eyebrow">Window Error</p>
            <h1>Trackly could not render this window.</h1>
            <p className="muted">
              {this.state.message || 'Unknown render error.'}
            </p>
            <button type="button" className="report-close-button" onClick={() => window.location.reload()}>
              Reload Window
            </button>
          </section>
        </main>
      );
    }

    return this.props.children;
  }
}
