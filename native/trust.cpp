// Embedded Authenticode only. No UI, downloads, execution or online revocation.
// https://learn.microsoft.com/windows/win32/api/wintrust/ns-wintrust-wintrust_data
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <wincrypt.h>
#include <wintrust.h>
#include <softpub.h>
#include <bcrypt.h>

extern "C" LONG vault_authenticode(HANDLE file, LPCWSTR path, BYTE* sha256,
                                   WCHAR* display, DWORD capacity, LONG* time_status) {
    WINTRUST_FILE_INFO subject{};
    subject.cbStruct = sizeof(subject);
    subject.pcwszFilePath = path;
    subject.hFile = file;
    WINTRUST_DATA data{};
    data.cbStruct = sizeof(data);
    data.dwUIChoice = WTD_UI_NONE;
    data.fdwRevocationChecks = WTD_REVOKE_NONE;
    data.dwUnionChoice = WTD_CHOICE_FILE;
    data.pFile = &subject;
    data.dwStateAction = WTD_STATEACTION_VERIFY;
    data.dwProvFlags = WTD_CACHE_ONLY_URL_RETRIEVAL | WTD_REVOCATION_CHECK_NONE | WTD_DISABLE_MD2_MD4;
    GUID policy = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    LONG status = WinVerifyTrust(static_cast<HWND>(INVALID_HANDLE_VALUE), &policy, &data);
    if (status == ERROR_SUCCESS) {
        // Inspect the signer selected by the verifying provider, not a separately
        // parsed certificate from a different signature in the same container.
        auto chain = WTHelperProvDataFromStateData(data.hWVTStateData);
        auto signer = chain ? WTHelperGetProvSignerFromChain(chain, 0, FALSE, 0) : nullptr;
        auto cert = signer && signer->csCertChain && signer->pasCertChain
            ? signer->pasCertChain[0].pCert : nullptr;
        DWORD size = 32;
        if (!cert || !cert->pCertInfo ||
            !CryptHashCertificate2(BCRYPT_SHA256_ALGORITHM, 0, nullptr, cert->pbCertEncoded,
                                   cert->cbCertEncoded, sha256, &size) || size != 32) {
            status = TRUST_E_SUBJECT_NOT_TRUSTED;
        } else {
            *time_status = CertVerifyTimeValidity(nullptr, cert->pCertInfo);
            CertGetNameStringW(cert, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, nullptr, display, capacity);
        }
    }
    data.dwStateAction = WTD_STATEACTION_CLOSE;
    WinVerifyTrust(static_cast<HWND>(INVALID_HANDLE_VALUE), &policy, &data);
    return status;
}
