import { createRoot } from 'react-dom/client';
import { App } from './App';
import { ErrorBoundary } from './ErrorBoundary';
import './index.css';

const requestedView = new URL(window.location.href).searchParams.get('view');
const viewMode =
  requestedView === 'timer' || requestedView === 'report'
    ? requestedView
    : 'main';

createRoot(document.getElementById('root')!).render(
  <ErrorBoundary>
    <App mode={viewMode} />
  </ErrorBoundary>,
);
