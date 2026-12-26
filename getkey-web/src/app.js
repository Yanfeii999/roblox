const LINKVERTISE_URL = "https://link-hub.net/11292777/EJ1gnKFXcKV1";

// Giới hạn tương tác trang vào nút lấy key/copy và điều hướng lấy key.
document.addEventListener("contextmenu", (event) => event.preventDefault());
document.addEventListener("dragstart", (event) => event.preventDefault());
document.addEventListener("selectstart", (event) => {
  if (!event.target.closest(".copy-fallback")) event.preventDefault();
});
document.addEventListener("copy", (event) => {
  if (!event.target.closest(".copy-fallback")) event.preventDefault();
});
document.addEventListener("keydown", (event) => {
  // Giữ Tab và phím kích hoạt nút để các nút lấy key/copy vẫn dùng được bằng bàn phím.
  if (["Tab", "Enter", " "].includes(event.key)) return;
  event.preventDefault();
  event.stopImmediatePropagation();
}, true);

const params = new URLSearchParams(window.location.search);
const step = params.get("step");
const content = document.getElementById("content");

const randomBytes = crypto.getRandomValues(new Uint8Array(8));
const randomToken = Array.from(randomBytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
window.history.replaceState({}, "", `/?r=${randomToken}`);

const referrer = document.referrer.toLowerCase();
const fromLinkvertise = ["linkvertise.com", "link-hub.net", "link-center.net", "link-target.net"]
  .some((domain) => referrer.includes(domain));

if (step === "verify" && fromLinkvertise) {
  content.innerHTML = `
    <p>Đã xác minh hoàn thành nhiệm vụ Linkvertise!</p>
    <button id="btnGetKey">Lấy Key TANKA</button>
    <div class="box" id="keyResult" style="display:none;"></div>
    <button id="btnCopyKey" style="display:none;">Copy Key</button>
  `;

  document.getElementById("btnGetKey").addEventListener("click", () => {
    const bytes = crypto.getRandomValues(new Uint8Array(8));
    const suffix = Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
    const key = `tanka_${suffix}`;
    const result = document.getElementById("keyResult");
    result.style.display = "block";
    result.textContent = key;
    const copyButton = document.getElementById("btnCopyKey");
    copyButton.style.display = "block";
    copyButton.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(key);
        copyButton.textContent = "Đã copy key";
      } catch {
        const field = document.createElement("textarea");
        field.className = "copy-fallback";
        field.value = key;
        field.setAttribute("readonly", "");
        field.style.position = "fixed";
        field.style.opacity = "0";
        document.body.appendChild(field);
        field.select();
        const copied = document.execCommand("copy");
        field.remove();
        copyButton.textContent = copied ? "Đã copy key" : "Không copy được — hãy thử lại";
      }
    });
    const button = document.getElementById("btnGetKey");
    button.disabled = true;
    button.textContent = "Đã cấp Key TANKA (Copy dán vào App)";
  }, { once: true });
} else {
  content.innerHTML = `
    <p class="warn">Bạn cần hoàn thành nhiệm vụ Linkvertise để mở khóa nút Get Key.</p>
    <button id="btnLinkvertise">Làm nhiệm vụ Get Key</button>
  `;
  document.getElementById("btnLinkvertise").addEventListener("click", () => {
    window.location.href = LINKVERTISE_URL;
  });
}
