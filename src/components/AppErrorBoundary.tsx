import { Component, type ErrorInfo, type ReactNode } from "react";

type AppErrorBoundaryProps = {
  children: ReactNode;
};

type AppErrorBoundaryState = {
  message: string | null;
};

export class AppErrorBoundary extends Component<
  AppErrorBoundaryProps,
  AppErrorBoundaryState
> {
  state: AppErrorBoundaryState = { message: null };

  static getDerivedStateFromError(error: Error): AppErrorBoundaryState {
    return { message: error.message || "The window failed to render." };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error(error, info.componentStack);
  }

  render() {
    if (this.state.message) {
      return (
        <div className="app-error">
          <p>Amba could not keep this view open.</p>
          <p>{this.state.message}</p>
        </div>
      );
    }
    return this.props.children;
  }
}
