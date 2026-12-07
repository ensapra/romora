<!-- Three pulsing dots while something loads; the same everywhere. -->
<div class="loading" aria-hidden="true"><span></span><span></span><span></span></div>

<style>
  .loading {
    display: flex;
    gap: 6px;
    padding: 20px 0;
  }
  span {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--muted);
    animation: pulse 1s infinite;
  }
  span:nth-child(2) {
    animation-delay: 0.15s;
  }
  span:nth-child(3) {
    animation-delay: 0.3s;
  }
  @keyframes pulse {
    50% {
      opacity: 0.2;
    }
  }
</style>
