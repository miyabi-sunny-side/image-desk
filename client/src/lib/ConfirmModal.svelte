<script lang="ts">
  import Modal from "./Modal.svelte";

  let {
    title,
    message,
    action,
    onconfirm,
    onclose,
  }: {
    title: string;
    message: string;
    /** The words of the button that does it. */
    action: string;
    onconfirm: () => void;
    onclose: () => void;
  } = $props();
</script>

<Modal {title} {onclose}>
  <p class="message">{message}</p>
  <div class="actions">
    <button class="btn" type="button" data-autofocus onclick={onclose}>
      キャンセル
    </button>
    <button class="btn danger" type="button" onclick={onconfirm}>
      {action}
    </button>
  </div>
</Modal>

<style lang="sass">
  .message
    margin: 0 0 var(--sp-4)
    font-size: var(--fs-sm)

  .actions
    display: flex
    justify-content: flex-end
    gap: var(--sp-2)

  .danger
    border-color: var(--c-danger)
    color: var(--c-danger)
</style>
