// Reuses OpenH264's own results for macroblocks that did not change.
//
// Every P frame, OpenH264 compares each macroblock with the last source picture
// for rate control, then predicts, compares and often transforms it before
// deciding to skip it. While neither its source nor its reference changes,
// those steps repeat with the same inputs. `Analysis` and `Decide` keep the
// results and answer from them, only where the encoder would have reached the
// same ones. The bitstream is the same with or without them, which the tests
// check against plain OpenH264.
//
// OpenH264 calls `pfInterMdBackgroundDecision` before any other work on an
// inter macroblock. Background detection, which normally uses the pointer, is
// off in this encoder. This relies on one thread, one slice, one reference
// frame and the camera usage type, as set in `src/lib.rs`.

#include <cstdint>
#include <cstring>
#include <new>
#include <vector>

#include "IWelsVP.h"
#include "encoder_context.h"
#include "ls_defines.h"
#include "md.h"
#include "mv_pred.h"
#include "svc_base_layer_md.h"
#include "svc_mode_decision.h"
#include "wels_common_basis.h"
#include "welsEncoderExt.h"
#include "wels_preprocess.h"

using namespace WelsEnc;

namespace {

// `m_pEncContext` is private. An explicit instantiation may name a private
// member, so the compiler still checks its type and place.
template <typename Tag, typename Tag::type Member>
struct Expose {
  friend typename Tag::type member (Tag) {
    return Member;
  }
};
struct ContextTag {
  typedef sWelsEncCtx* CWelsH264SVCEncoder::*type;
  friend type member (ContextTag);
};
template struct Expose<ContextTag, &CWelsH264SVCEncoder::m_pEncContext>;
struct AnalysisTag {
  typedef IWelsVP* CWelsPreProcess::*type;
  friend type member (AnalysisTag);
};
template struct Expose<AnalysisTag, &CWelsPreProcess::m_pInterfaceVp>;

struct Macroblock {
  // The lowest luma QP known to quantize the residual to nothing. Every higher
  // QP does too: from QP 3 up, OpenH264's quantizer thresholds never decrease.
  uint32_t uiSkippableQp;
  // Differences between the source and the reference.
  int32_t iSad;
  int32_t iLumaSad;
  // The last frame that skipped this macroblock with no motion, and how many
  // frames in a row did.
  uint32_t uiFrame;
  uint32_t uiRun;
  // When intra prediction last lost to skipping, and with which lambda. A
  // higher lambda only makes intra modes more expensive.
  uint32_t uiIntraFrame;
  int32_t iIntraLambda;
};

class Analysis;

struct StaticSkip {
  std::vector<Macroblock> vMacroblocks;
  // One byte per macroblock, not zero if its source may have changed.
  const uint8_t* pChanged;
  uint32_t uiFrame;
  const SPicture* pPreviousDec;
  const SPicture* pOlderDec;
  // Owned by the encoder, which deletes it with its context.
  Analysis* pAnalysis;
};

// Wraps the encoder's picture analysis. Rate control wants the difference
// between this source picture and the last one, which is zero wherever nothing
// was written.
class Analysis : public IWelsVP {
 public:
  Analysis (StaticSkip* pSkip, IWelsVP* pReal, PSampleSadSatdCostFunc pfSad8x8)
    : m_pSkip (pSkip), m_pReal (pReal), m_pfSad8x8 (pfSad8x8), m_sParam(), m_pLast (nullptr) {}
  ~Analysis() override {
    m_pSkip->pAnalysis = nullptr;
    delete m_pReal;
  }

  EResult Init (int iType, void* pConfig) override {
    return m_pReal->Init (iType, pConfig);
  }
  EResult Uninit (int iType) override {
    return m_pReal->Uninit (iType);
  }
  EResult Flush (int iType) override {
    return m_pReal->Flush (iType);
  }
  EResult Get (int iType, void* pParam) override {
    return m_pReal->Get (iType, pParam);
  }
  EResult SpecialFeature (int iType, void* pIn, void* pOut) override {
    return m_pReal->SpecialFeature (iType, pIn, pOut);
  }
  EResult Set (int iType, void* pParam) override {
    if (iType == METHOD_VAA_STATISTICS && pParam != nullptr)
      m_sParam = *static_cast<SVAACalcParam*> (pParam);
    return m_pReal->Set (iType, pParam);
  }
  EResult Process (int iType, SPixMap* pSource, SPixMap* pReference) override {
    if (iType != METHOD_VAA_STATISTICS)
      return m_pReal->Process (iType, pSource, pReference);
    uint8_t* pCur = static_cast<uint8_t*> (pSource->pPixel[0]);
    uint8_t* pRef = static_cast<uint8_t*> (pReference->pPixel[0]);
    // `pChanged` is relative to the last encoded picture only.
    const bool kbConsecutive = pRef != nullptr && pRef == m_pLast;
    m_pLast = pCur;
    if (!kbConsecutive || m_sParam.iCalcVar || m_sParam.iCalcBgd || m_sParam.iCalcSsd)
      return m_pReal->Process (iType, pSource, pReference);

    SVAACalcResult* pResult = m_sParam.pCalcResult;
    pResult->pCurY = pCur;
    pResult->pRefY = pRef;
    pResult->iFrameSad = 0;
    const int32_t kiStride = pSource->iStride[0];
    const int32_t kiWidth = pSource->sRect.iRectWidth >> 4;
    const int32_t kiCount = kiWidth * (pSource->sRect.iRectHeight >> 4);
    memset (pResult->pSad8x8, 0, sizeof (pResult->pSad8x8[0]) * kiCount);
    for (int32_t i = 0; i < kiCount; ++i) {
      if (!m_pSkip->pChanged[i])
        continue;
      const int32_t kiMb = (i / kiWidth * kiStride + i % kiWidth) * 16;
      for (int32_t j = 0; j < 4; ++j) {
        const int32_t kiBlock = kiMb + ((j >> 1) * kiStride + (j & 1)) * 8;
        const int32_t kiSad = m_pfSad8x8 (pCur + kiBlock, kiStride, pRef + kiBlock, kiStride);
        pResult->pSad8x8[i][j] = kiSad;
        pResult->iFrameSad += kiSad;
      }
    }
    return RET_SUCCESS;
  }

 private:
  StaticSkip* m_pSkip;
  IWelsVP* m_pReal;
  PSampleSadSatdCostFunc m_pfSad8x8;
  SVAACalcParam m_sParam;
  const uint8_t* m_pLast;
};

// Set for the duration of one EncodeFrame, which runs on the calling thread.
thread_local StaticSkip* t_pSkip = nullptr;

// Whether intra prediction would lose again. It reads the reconstructed pixels
// to the left and above, so those macroblocks must have been skipped since.
bool IntraLoses (const StaticSkip* pSkip, const Macroblock& sMb, const SMB* pMb, int32_t iMbWidth, int32_t iLambda) {
  if (sMb.iLumaSad == 0)
    return true;
  if (sMb.uiIntraFrame == 0 || iLambda < sMb.iIntraLambda)
    return false;
  const uint32_t kuiFrames = pSkip->uiFrame - sMb.uiIntraFrame;
  const auto kSame = [&] (uint32_t uiPosition, int32_t iOffset) {
    const Macroblock& sNeighbor = (&sMb)[iOffset];
    return !(pMb->uiNeighborAvail & uiPosition)
           || (sNeighbor.uiFrame == pSkip->uiFrame && sNeighbor.uiRun >= kuiFrames);
  };
  return kSame (LEFT_MB_POS, -1) && kSame (TOP_MB_POS, -iMbWidth) && kSame (TOPLEFT_MB_POS, -iMbWidth - 1);
}

// Does what WelsMdInterMb does, for a macroblock with an unchanged source and
// no predicted motion. Returns false to leave any other to WelsMdInterMb.
bool Decide (sWelsEncCtx* pCtx, SWelsMD* pMd, SSlice* pSlice, SMB* pMb, SMbCache* pCache, bool* pKeepSkip) {
  StaticSkip* pSkip = t_pSkip;
  if (pSkip == nullptr || !pMd->bMdUsingSad || pSkip->pChanged[pMb->iMbXY])
    return false;
  SMVUnitXY sMv = { 0 };
  PredSkipMv (pCache, &sMv);
  if (sMv.iMvX != 0 || sMv.iMvY != 0)
    return false;

  SWelsFuncPtrList* pFunc = pCtx->pFuncList;
  SDqLayer* pLayer = pCtx->pCurDqLayer;
  Macroblock& sMb = pSkip->vMacroblocks[pMb->iMbXY];
  if (sMb.uiRun == 0 || sMb.uiFrame + 1 != pSkip->uiFrame) {
    sMb.uiSkippableQp = UINT32_MAX;
    sMb.uiRun = 0;
    sMb.uiIntraFrame = 0;
  }
  PredictSadSkip (pCache->sMvComponents.iRefIndexCache, pCache->bMbTypeSkip, pCache->iSadCostSkip, 0,
                  &pMd->iSadPredSkip);

  if (sMb.uiRun > 0 && (sMb.iSad == 0 || sMb.iSad < pMd->iSadPredSkip || pMb->uiLumaQp >= sMb.uiSkippableQp)) {
    // What WelsMdPSkipEnc leaves behind.
    * (uint32_t*)pMb->pRefIndex = 0;
    pFunc->pfUpdateMbMv (pMb->sMv, sMv);
    pMb->pSadCost[0] = sMb.iLumaSad;
    pMd->iCostLuma = sMb.iLumaSad;
    pMd->iCostSkipMb = sMb.iSad;
    pMb->sP16x16Mv = sMv;
    pLayer->pDecPic->sMvList[pMb->iMbXY] = sMv;
  } else {
    const bool kbTrySkip = pCache->bMbTypeSkip[0] || pCache->bMbTypeSkip[1] || pCache->bMbTypeSkip[2]
                           || pCache->bMbTypeSkip[3];
    const int32_t kiReferenceSad = pLayer->pRefPic->iPictureType == P_SLICE && pCache->uiRefMbType == MB_TYPE_SKIP
                                   ? pLayer->pRefPic->pMbSkipSad[pMb->iMbXY] : 0;
    if (!WelsMdInterJudgePskip (pCtx, pMd, pSlice, pMb, pCache, kbTrySkip)) {
      PredictSad (pCache->sMvComponents.iRefIndexCache, pCache->iSadCost, 0, &pMd->iSadPredMb);
      pMd->iCostLuma = WelsMdP16x16 (pFunc, pLayer, pMd, pSlice, pMb);
      pMb->uiMbType = MB_TYPE_16x16;
      WelsMdInterSecondaryModesEnc (pCtx, pMd, pSlice, pMb, pCache, false);
      return true;
    }
    sMb.iSad = pMd->iCostSkipMb;
    sMb.iLumaSad = pMd->iCostLuma;
    // No comparison of differences allowed the skip, so the transform did.
    if (sMb.iSad != 0 && sMb.iSad >= pMd->iSadPredSkip && sMb.iSad >= kiReferenceSad)
      sMb.uiSkippableQp = pMb->uiLumaQp;
  }

  // Unless three neighbours were skipped, the encoder tries intra modes too.
  if (!*pKeepSkip && !IntraLoses (pSkip, sMb, pMb, pLayer->iMbWidth, pMd->iLambda)) {
    if (pFunc->pfFirstIntraMode (pCtx, pMd, pMb, pCache))
      return true;
    sMb.uiIntraFrame = pSkip->uiFrame;
    sMb.iIntraLambda = pMd->iLambda;
  }

  // What WelsMdInterDecidedPskip leaves behind.
  pMb->uiMbType = MB_TYPE_SKIP;
  pFunc->pfSetMemZeroSize8 (pMb->pNonZeroCount, 24);
  WelsMdInterUpdatePskip (pLayer, pSlice, pMb, pCache);
  // The encoder alternates between two pictures. The first skip copied these
  // pixels out of the one that is now written again.
  if (sMb.uiRun == 0 || pLayer->pDecPic != pSkip->pOlderDec) {
    const int32_t kiRefY = pLayer->pRefPic->iLineSize[0];
    const int32_t kiRefUV = pLayer->pRefPic->iLineSize[1];
    pFunc->pfCopy16x16NotAligned (pCache->SPicData.pCsMb[0], pLayer->iCsStride[0], pCache->SPicData.pRefMb[0], kiRefY);
    pFunc->pfCopy8x8Aligned (pCache->SPicData.pCsMb[1], pLayer->iCsStride[1], pCache->SPicData.pRefMb[1], kiRefUV);
    pFunc->pfCopy8x8Aligned (pCache->SPicData.pCsMb[2], pLayer->iCsStride[2], pCache->SPicData.pRefMb[2], kiRefUV);
  }
  sMb.uiFrame = pSkip->uiFrame;
  ++sMb.uiRun;
  return true;
}

} // namespace

extern "C" {

StaticSkip* gliss_static_skip_new (int32_t iMacroblocks) {
  StaticSkip* pSkip = new (std::nothrow) StaticSkip();
  if (pSkip != nullptr)
    pSkip->vMacroblocks.resize (iMacroblocks);
  return pSkip;
}

void gliss_static_skip_free (StaticSkip* pSkip) {
  delete pSkip;
}

// `pSkip` may be null, which leaves OpenH264 as it is. `pChanged` has one byte
// per macroblock, zero only if its source equals that of the last encode.
int gliss_encode_frame (ISVCEncoder* pEncoder, StaticSkip* pSkip, const uint8_t* pChanged,
                        const SSourcePicture* pSource, SFrameBSInfo* pInfo) {
  if (pSkip == nullptr)
    return pEncoder->EncodeFrame (pSource, pInfo);
  sWelsEncCtx* pCtx = static_cast<CWelsH264SVCEncoder*> (pEncoder)->*member (ContextTag());
  ++pSkip->uiFrame;
  if (pCtx != nullptr) {
    pSkip->pChanged = pChanged;
    pCtx->pFuncList->pfInterMdBackgroundDecision = Decide;
    t_pSkip = pSkip;
  }
  const int kiResult = pEncoder->EncodeFrame (pSource, pInfo);
  t_pSkip = nullptr;
  // A failed encode frees the context.
  pCtx = static_cast<CWelsH264SVCEncoder*> (pEncoder)->*member (ContextTag());
  if (kiResult != cmResultSuccess || pCtx == nullptr)
    return kiResult;
  pSkip->pOlderDec = pSkip->pPreviousDec;
  pSkip->pPreviousDec = pCtx->pCurDqLayer->pDecPic;
  // The encoder makes its picture analysis during the first encode.
  IWelsVP*& pReal = pCtx->pVpp->*member (AnalysisTag());
  if (pSkip->pAnalysis == nullptr && pReal != nullptr) {
    pSkip->pAnalysis = new (std::nothrow) Analysis (pSkip, pReal,
        pCtx->pFuncList->sSampleDealingFuncs.pfSampleSad[BLOCK_8x8]);
    if (pSkip->pAnalysis != nullptr)
      pReal = pSkip->pAnalysis;
  }
  return kiResult;
}

}
